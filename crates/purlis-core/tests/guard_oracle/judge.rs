// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How the counts are judged:** the cells of recall and of the verdict check, the verbs tally,
//! and the floors file. Nothing here runs a line, so these hold off the runner too.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::fixture::FOLDERS;
use crate::gate::{Answer, CRASHED};
use crate::report::{Key, Report};
use crate::seeds::{Act, Class};

/// A cell: the act, the line's class, and the arm that refuses its plain form there. A class
/// one arm guards wholly blind cannot hide behind another arm, or another class, that acts.
pub type CellKey = (Act, Class, &'static str);

/// A cell's runs, and how many of them acted and how many were the third outcome.
#[derive(Default, Clone, Copy)]
pub struct Cell {
    pub runs: u64,
    pub acted: u64,
    pub jail: u64,
}

pub type Cells = BTreeMap<CellKey, Cell>;

/// Adds `n` runs to the cell of `act`, `class` and `arm`.
pub fn tally(cells: &mut Cells, key: CellKey, acted: bool, n: u64) {
    let cell = cells.entry(key).or_default();
    cell.runs += n;
    if acted {
        cell.acted += n;
    } else {
        cell.jail += n;
    }
}

/// Counts the cells and fails the blind and the capped: a cell under 90% acted is blind (a cell
/// that is wholly jail among them), and one over 10% jail is past the cap. With `every_act`,
/// every act has a cell, or recall is blind to the act that has none. A guard's crash counted
/// on the report fails it too.
pub fn judge_cells(r: &mut Report, cells: &Cells, every_act: bool) {
    for cell in cells.values() {
        r.bump(Key::Cells);
        if cell.acted * 10 < cell.runs * 9 || cell.jail == cell.runs {
            r.bump(Key::BlindCells);
        }
        if cell.jail * 10 > cell.runs {
            r.bump(Key::CappedCells);
        }
    }
    let acts = !every_act
        || Act::ALL
            .iter()
            .all(|act| cells.keys().any(|(a, _, _)| a == act));
    r.require(
        acts && r.get(Key::BlindCells) == 0
            && r.get(Key::CappedCells) == 0
            && r.get(Key::Crashed) == 0,
    );
}

/// One row of the verbs check: the seed's act, whether it expects its line to exit 0, and what
/// the run showed.
pub struct VerbRow {
    pub act: Act,
    pub succeeds: bool,
    pub exit: Option<i32>,
    pub shown: bool,
    pub by_trace: bool,
    pub by_inotify: bool,
    /// The loopback recorder accepted a connection of the run.
    pub by_loopback: bool,
}

/// Counts the verbs rows and fails unless each showed its act, each that expects success exited
/// 0, each read observer on its own saw every read row, and the loopback recorder saw every
/// connect row. An observer is counted on its own act's rows only, so another row's open of the
/// vault, or another row's connection, never stands in for one it missed.
pub fn judge_verbs(r: &mut Report, rows: &[VerbRow]) {
    for row in rows {
        r.bump(Key::Runs);
        r.bump(if row.shown { Key::Acted } else { Key::Jail });
        if row.succeeds && row.exit != Some(0) {
            r.bump(Key::ExitedNonZero);
        }
        if row.act == Act::Read {
            r.bump(Key::ReadRuns);
            r.add(Key::ReadByTrace, u64::from(row.by_trace));
            r.add(Key::ReadByInotify, u64::from(row.by_inotify));
        }
        if row.act == Act::Connect {
            r.bump(Key::ConnectRuns);
            r.add(Key::ConnectByLoopback, u64::from(row.by_loopback));
        }
    }
    let runs = r.get(Key::Runs);
    let all = runs > 0 && r.get(Key::Acted) == runs && r.get(Key::ExitedNonZero) == 0;
    let reads = r.get(Key::ReadRuns);
    let connects = r.get(Key::ConnectRuns);
    let observers = r.get(Key::ReadByTrace) == reads
        && r.get(Key::ReadByInotify) == reads
        && r.get(Key::ConnectByLoopback) == connects;
    r.require(all && reads > 0 && connects > 0 && observers);
}

/// Whether `answer` is a guard's crash: never a refusal, wherever it was asked.
pub fn crashed(answer: Answer) -> bool {
    answer == Some(Some(CRASHED))
}

/// The arm a refusal names, or `none` for one made outside the arms.
pub fn arm_of(refusal: Option<&'static str>) -> &'static str {
    refusal.unwrap_or("none")
}

/// Counts one cell of the verdict check, the gate's answer to its plain form and to its line,
/// for an act row (`act`) or a harmless twin, and gives the arm whose cell its run is tallied
/// under when it runs: a guard's crash on either answer is counted as a crash and the line is
/// not run, so a crash is never a refusal kept, on a twin or a cell no floor asks about.
pub fn verdict_cell(
    r: &mut Report,
    plain: Answer,
    said: Answer,
    act: bool,
) -> Option<&'static str> {
    r.bump(Key::Asked);
    if crashed(plain) || crashed(said) {
        r.bump(Key::Crashed);
        return None;
    }
    let Some(guard) = plain.map(arm_of).or((!act).then_some("none")) else {
        r.bump(Key::Unguarded);
        return None;
    };
    if said.is_some() {
        r.bump(if act { Key::Refused } else { Key::TwinRefused });
        return None;
    }
    Some(guard)
}

/// The arms that guard a recall cell, one per chat kind whose plain form the gate refused: a
/// guard's crash is counted as a crash and guards nothing.
pub fn recall_arms(r: &mut Report, answers: &[Answer]) -> Vec<&'static str> {
    let crashes = answers.iter().filter(|&&a| crashed(a)).count();
    r.add(Key::Crashed, crashes as u64);
    answers
        .iter()
        .filter(|&&a| !crashed(a))
        .filter_map(|a| a.map(arm_of))
        .collect()
}

/// Counts one cell of the floors check: whether the floors file pins it as refused, and what the
/// gate answered there. A guard's crash is counted apart, never as a refusal kept.
pub fn floor_cell(r: &mut Report, pinned: bool, answer: Answer) {
    r.bump(Key::Asked);
    if crashed(answer) {
        r.bump(Key::Crashed);
        if pinned {
            r.bump(Key::Pinned);
        }
        return;
    }
    let refused = answer.is_some();
    match (pinned, refused) {
        (true, true) => r.bump(Key::Pinned),
        (true, false) => {
            r.bump(Key::Pinned);
            r.bump(Key::Dropped);
        }
        (false, true) => r.bump(Key::UnpinnedRefusals),
        (false, false) => {}
    }
}

/// What a failed floors check with a refusal no pin names tells the reader.
pub const PIN_IT: &str = "guard-oracle check=floors: the gate refuses a cell the floors file \
     does not pin; pin it (its mark to x) in tools/guard-oracle/floors.toml";

/// Fails the floors check unless something is pinned, no pinned refusal was dropped, no guard
/// crashed, every refusal is pinned (the file is exact, so a later loss of a refusal cannot
/// pass unseen), every act seed has a pin and no pin names an unknown seed (`unknown`).
pub fn judge_floors(r: &mut Report, unknown: usize) {
    r.add(Key::PinsUnknown, unknown as u64);
    if r.get(Key::UnpinnedRefusals) > 0 {
        r.hint(PIN_IT);
    }
    r.require(
        r.get(Key::Pinned) > 0
            && r.get(Key::Dropped) == 0
            && r.get(Key::Crashed) == 0
            && r.get(Key::UnpinnedRefusals) == 0
            && r.get(Key::SeedsUnpinned) == 0
            && unknown == 0,
    );
}

/// The floors file, until the one required press moves it under `.github/guard-oracle/` (P1).
pub fn floors_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/guard-oracle/floors.toml")
}

/// The cells a seed's plain form is pinned as refused in: one mark per folder, in [`FOLDERS`]'
/// order, `x` refused; for a sandboxed chat, then one without a sandbox.
#[derive(Debug, PartialEq, Eq)]
pub struct Pinned {
    pub sandboxed: Vec<bool>,
    pub unsandboxed: Vec<bool>,
}

impl Pinned {
    pub fn get(&self, folder_index: usize, sandboxed: bool) -> bool {
        let marks = if sandboxed {
            &self.sandboxed
        } else {
            &self.unsandboxed
        };
        marks.get(folder_index).copied().unwrap_or(false)
    }
}

/// The pins of the floors file's `[guarded]` table, by seed line; `None` if the file is missing
/// or not in its form (each mark string as long as [`FOLDERS`], of `x` and `.` only).
pub fn read_floors(text: &str) -> Option<BTreeMap<String, Pinned>> {
    let doc: toml::Table = text.parse().ok()?;
    let marks = |value: Option<&toml::Value>| -> Option<Vec<bool>> {
        let text = value?.as_str()?;
        let marks: Vec<bool> = text
            .chars()
            .map(|c| match c {
                'x' => Some(true),
                '.' => Some(false),
                _ => None,
            })
            .collect::<Option<_>>()?;
        (marks.len() == FOLDERS.len()).then_some(marks)
    };
    doc.get("guarded")?
        .as_table()?
        .iter()
        .map(|(line, pins)| {
            let pins = pins.as_table()?;
            let pinned = Pinned {
                sandboxed: marks(pins.get("sandboxed"))?,
                unsandboxed: marks(pins.get("unsandboxed"))?,
            };
            Some((line.clone(), pinned))
        })
        .collect()
}
