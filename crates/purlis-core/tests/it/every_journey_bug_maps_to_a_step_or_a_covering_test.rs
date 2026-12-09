// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each forge journey's bug table holds the audit's list, and every row points at something
//! real** (spec-verified-forge §6.3, "Bug tables"; #8834).
//!
//! The escaped-defect audit of 2026-12-03 named the bugs journeys J1 and J4 cover. Each journey
//! file opens with a table that maps every one of them to a step of the journey, or to
//! `not this journey: covered by <test path::name>`, or, for a bug still open, to the issue that
//! tracks it. This test reads both tables and fails when:
//!
//! - a bug of the audit's list has no row, or a row names a bug the list does not;
//! - a row names a step the journey has no `// N.` comment for;
//! - a covering test's file is not there, or has no `fn` of that name;
//! - a row is neither a step, a covering test, nor an issue that tracks it;
//! - one of the bugs the spec says are not J4's (#8632, #8651, #7875, #7928, #8570, #8620) is
//!   mapped to a step.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use regex::Regex;

/// The audit's J1 list (escaped-defect audit 2026-12-03, "Journeys", J1).
const J1_AUDIT: &[u32] = &[
    7485, 7494, 7544, 7679, 7680, 7689, 8022, 8023, 8569, 8618, 8619, 8621, 8622, 8624, 8677,
];
/// The audit's J4 list (escaped-defect audit 2026-12-03, "Journeys", J4).
const J4_AUDIT: &[u32] = &[
    7486, 7487, 7529, 7841, 7875, 7928, 8025, 8570, 8620, 8632, 8651,
];
/// The J4 bugs the spec says are no step of J4's (§6.3, "Bug tables").
const NOT_J4: &[u32] = &[8632, 8651, 7875, 7928, 8570, 8620];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// One row of a bug table: the bug and where it is checked.
struct Row {
    bug: u32,
    place: String,
}

/// The rows of `text`'s bug table: every `//! | #NNNN … | … |` line.
fn rows(text: &str) -> Vec<Row> {
    let row = Regex::new(r"^//! \| #(\d+) [^|]*\| (.*) \|$").unwrap();
    text.lines()
        .filter_map(|line| row.captures(line))
        .map(|c| Row {
            bug: c[1].parse().unwrap(),
            place: c[2].to_owned(),
        })
        .collect()
}

/// What is wrong with the table of the journey at `path`, against the audit's `audit`.
fn faults(path: &str, audit: &[u32], not_a_step: &[u32]) -> Vec<String> {
    let text = std::fs::read_to_string(root().join(path))
        .unwrap_or_else(|why| panic!("{path} is read: {why}"));
    let rows = rows(&text);
    let mut faults = Vec::new();
    let listed: BTreeSet<u32> = audit.iter().copied().collect();
    let tabled: BTreeSet<u32> = rows.iter().map(|r| r.bug).collect();
    for missing in listed.difference(&tabled) {
        faults.push(format!("{path}: #{missing} of the audit has no row"));
    }
    for extra in tabled.difference(&listed) {
        faults.push(format!("{path}: #{extra} is not on the audit's list"));
    }
    if rows.len() != tabled.len() {
        faults.push(format!("{path}: a bug has two rows"));
    }
    let step = Regex::new(r"\bstep (\d+)\b").unwrap();
    let covered = Regex::new(r"`([^`]+\.rs)::([a-z0-9_]+)`").unwrap();
    let tracked = Regex::new(r"tracked by #(\d+)").unwrap();
    for row in &rows {
        let not_this = row.place.starts_with("not this journey:");
        if not_this {
            let tests: Vec<_> = covered.captures_iter(&row.place).collect();
            let tickets: Vec<_> = tracked.captures_iter(&row.place).collect();
            if tests.is_empty() && tickets.is_empty() {
                faults.push(format!(
                    "{path}: #{} is not this journey's, and names no covering test and no issue",
                    row.bug
                ));
            }
            for test in tests {
                let (file, name) = (&test[1], &test[2]);
                match std::fs::read_to_string(root().join(file)) {
                    Ok(source) if source.contains(&format!("fn {name}(")) => {}
                    Ok(_) => faults.push(format!(
                        "{path}: #{}'s covering test {name} is not in {file}",
                        row.bug
                    )),
                    Err(_) => faults.push(format!(
                        "{path}: #{}'s covering test's file {file} is not there",
                        row.bug
                    )),
                }
            }
            continue;
        }
        if not_a_step.contains(&row.bug) {
            faults.push(format!(
                "{path}: #{} is mapped to a step, and the spec says it is not this journey's",
                row.bug
            ));
        }
        let steps: Vec<u32> = step
            .captures_iter(&row.place)
            .map(|c| c[1].parse().unwrap())
            .collect();
        if steps.is_empty() {
            faults.push(format!(
                "{path}: #{} names neither a step nor a covering test: {}",
                row.bug, row.place
            ));
        }
        for n in steps {
            let comment = Regex::new(&format!(r"(?m)^\s*// {n}\. ")).unwrap();
            if !comment.is_match(&text) {
                faults.push(format!(
                    "{path}: #{} names step {n}, which the journey has no `// {n}.` for",
                    row.bug
                ));
            }
        }
    }
    faults
}

#[test]
fn every_j1_and_j4_bug_of_the_audit_maps_to_a_step_or_a_covering_test() {
    purlis_core::unsteered!();
    let mut faults = faults(
        "crates/purlis-core/tests/it/journey_j1_a_chat_uses_gh_on_its_repo.rs",
        J1_AUDIT,
        &[],
    );
    faults.extend(faults_of_j4());
    assert!(
        faults.is_empty(),
        "the journeys' bug tables:\n{}",
        faults.join("\n")
    );
}

fn faults_of_j4() -> Vec<String> {
    faults(
        "app/src-tauri/src/forgewiring/journey_j4.rs",
        J4_AUDIT,
        NOT_J4,
    )
}

#[test]
fn a_table_that_drops_a_bug_or_names_a_test_that_is_not_there_is_a_fault() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("journey.rs");
    std::fs::write(
        &file,
        "//! | #1 one | step 1 |\n\
         //! | #2 two | not this journey: covered by `nowhere/at_all.rs::a_test` |\n\
         //! | #4 four | step 9 |\n\
         //! | #5 five | not this journey: open, tracked by #5 itself |\n\
         \n\
         // 1. The one step.\n",
    )
    .unwrap();
    let path = file.display().to_string();
    // `root().join` of an absolute path is the path itself.
    let found = faults(&path, &[1, 2, 3, 4, 5], &[4]);
    let said = found.join("\n");
    assert!(said.contains("#3 of the audit has no row"), "{said}");
    assert!(said.contains("nowhere/at_all.rs is not there"), "{said}");
    assert!(said.contains("names step 9"), "{said}");
    assert!(said.contains("#4 is mapped to a step"), "{said}");
    assert!(!said.contains("#1"), "{said}");
    assert!(!said.contains("#5"), "{said}");
}
