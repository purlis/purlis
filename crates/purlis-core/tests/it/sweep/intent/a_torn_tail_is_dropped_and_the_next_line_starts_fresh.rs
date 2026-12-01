// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A torn tail is dropped, and the next line starts fresh** (R-101): a mark file ending
//! mid-line reads without its tail; the next append writes `\n` before its line, so it never
//! welds onto the tail; every append is followed by `sync_data`, and the folder is synced once,
//! after the file's first line (and `removing/`'s parent once, when `removing/` is made).

use purlis_core::sweep::intent::MarkFile;
use purlis_core::sweep::{Records, Step, StepKind, Syncs};

use super::{TS, mark, marked, state};

#[test]
fn a_torn_tail_is_dropped_and_the_next_line_starts_fresh() {
    purlis_core::unsteered!();
    let (s, volume) = state();
    let m = mark("fix-a", 1);
    s.records.step(&m, marked(&m, 1)).unwrap();
    assert_eq!(
        volume.syncs(),
        Syncs { data: 1, dirs: 2 },
        "the first line: its file's folder, and `removing/` itself, just made, in its parent"
    );

    // A torn tail: half a line, no newline.
    let file = s.records.file_of(m.id);
    let whole = std::fs::read_to_string(&file).unwrap();
    let tail = r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","step":"remo"#;
    std::fs::write(&file, format!("{whole}{tail}")).unwrap();
    let kinds = |s: &super::State| match s.records.read(m.id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(kinds(&s), [StepKind::Marked], "read without its tail");

    // The next append starts on a line of its own. The old tail then reads as a whole line
    // that does not parse, so the writer is told the mark cannot be read, and holds.
    assert!(
        s.records
            .step(&m, Step::Removed { ts: TS.to_owned() })
            .is_err()
    );
    let text = std::fs::read_to_string(&file).unwrap();
    let removed = format!(
        r#"{{"v":1,"mark":"{}","step":"removed","ts":"{TS}"}}"#,
        m.id
    );
    assert_eq!(text, format!("{whole}{tail}\n{removed}\n"));
    // The old tail is now a whole line that does not parse: the mark is unreadable, as a
    // garbage line makes it (R-102), never read as a mark that ended.
    assert!(matches!(
        s.records.read(m.id).unwrap(),
        Some(MarkFile::Unreadable(Some(_)))
    ));
    assert_eq!(
        volume.syncs(),
        Syncs { data: 2, dirs: 2 },
        "sync_data per append, and the folder once"
    );

    // A file that ends on its newline gets none written before the next line.
    let n = mark("fix-b", 2);
    s.records.step(&n, marked(&n, 1)).unwrap();
    s.records
        .step(&n, Step::Removed { ts: TS.to_owned() })
        .unwrap();
    let text = std::fs::read_to_string(s.records.file_of(n.id)).unwrap();
    assert!(!text.contains("\n\n"), "{text}");
    assert_eq!(text.lines().count(), 2);
    assert_eq!(kinds_of(&s, n.id), [StepKind::Marked, StepKind::Removed]);
    assert_eq!(volume.syncs(), Syncs { data: 4, dirs: 3 });

    // A mark whose first line is not `marked` or `clearing` names no folder of its own: it is
    // unreadable, never passed by.
    let o = mark("fix-c", 3);
    std::fs::write(
        s.records.file_of(o.id),
        format!(
            "{{\"v\":1,\"mark\":\"{}\",\"step\":\"removed\",\"ts\":\"{TS}\"}}\n",
            o.id
        ),
    )
    .unwrap();
    assert!(matches!(
        s.records.read(o.id).unwrap(),
        Some(MarkFile::Unreadable(None))
    ));
}

fn kinds_of(s: &super::State, id: ulid::Ulid) -> Vec<StepKind> {
    match s.records.read(id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect(),
        other => panic!("{other:?}"),
    }
}
