// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Removed files survive torn and foreign lines** (R-526's intent half, A2.2): what steps 12
//! to 15 and the next run's roll-forward read of a mark, its steps (`steps_of`) and whether a
//! Restore of it began (`restoring`), drop a torn tail, refuse a garbage line and a torn tail an
//! append made whole, and pass over a line of a step they do not know. Refused, a roll-forward
//! writes nothing and a pending delete stays owed: never read as a mark that ended, nor as a
//! Restore that did not begin.

use std::path::PathBuf;

use purlis_core::sweep::intent::restore_file;
use purlis_core::sweep::{Mark, Records, Step, StepKind};

use super::{TS, mark, marked, state};

/// `mark`'s restore record, beside its intent record.
fn restore_of(s: &super::State, m: &Mark) -> PathBuf {
    s.records.file_of(m.id).with_file_name(restore_file(m.id))
}

#[test]
fn removed_files_survive_torn_and_foreign_lines() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let m = mark("fix-a", 1);
    s.records.step(&m, marked(&m, std::process::id())).unwrap();
    let kinds = |s: &super::State| -> Vec<StepKind> {
        s.records
            .steps_of(m.id)
            .unwrap()
            .expect("its steps")
            .iter()
            .map(Step::kind)
            .collect()
    };

    // The intent record: a torn tail is dropped.
    let file = s.records.file_of(m.id);
    let whole = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        format!("{whole}{{\"v\":1,\"mark\":\"{}\",\"step\":\"rem", m.id),
    )
    .unwrap();
    assert_eq!(kinds(&s), [StepKind::Marked]);
    // An append after it makes the tail a whole line that does not parse: refused.
    assert!(
        s.records
            .step(&m, Step::Removed { ts: TS.to_owned() })
            .is_err()
    );
    assert!(s.records.steps_of(m.id).is_err(), "never read as ended");
    // A garbage line is refused the same.
    std::fs::write(&file, format!("{whole}not json\n")).unwrap();
    assert!(s.records.steps_of(m.id).is_err());
    std::fs::write(&file, &whole).unwrap();
    assert_eq!(kinds(&s), [StepKind::Marked]);

    // The restore record: none is no Restore.
    let restore = restore_of(&s, &m);
    assert!(!s.records.restoring(&m).unwrap());
    let line = |step: &str| format!("{{\"v\":1,\"mark\":\"{}\",\"step\":\"{step}\"}}\n", m.id);
    // A line of a step it does not know is passed over; a torn tail is dropped.
    std::fs::write(
        &restore,
        format!("{}{{\"v\":1,\"step\":\"rest", line("asked")),
    )
    .unwrap();
    assert!(!s.records.restoring(&m).unwrap());
    // An append after the torn tail makes it a garbage line: refused, never "not begun".
    std::fs::write(
        &restore,
        format!(
            "{}{{\"v\":1,\"step\":\"rest\n{}",
            line("asked"),
            line("restoring")
        ),
    )
    .unwrap();
    assert!(s.records.restoring(&m).is_err());
    std::fs::write(&restore, format!("{}garbage\n", line("asked"))).unwrap();
    assert!(s.records.restoring(&m).is_err());
    // Whole, it reads as begun.
    std::fs::write(&restore, format!("{}{}", line("asked"), line("restoring"))).unwrap();
    assert!(s.records.restoring(&m).unwrap());
    std::fs::write(&restore, line("restored")).unwrap();
    assert!(s.records.restoring(&m).unwrap());
}
