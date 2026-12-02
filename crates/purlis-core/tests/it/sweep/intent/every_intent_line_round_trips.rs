// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every line kind of the intent record round-trips** (R-103): design §3.4's five example
//! lines byte for byte, and, written through the real records, the file holds exactly them; each
//! other kind, written and read back, is what was written.

use purlis_core::sweep::intent::MarkFile;
use purlis_core::sweep::{
    BranchOutcome, Digests, FailWhy, IntentLine, Mark, Place, PlaceRoot, Records, SetAsideWhy,
    Step, StepKind,
};

use super::{EXAMPLE_LINES, MARK, TS, example, folder, state};

#[test]
fn every_intent_line_round_trips() {
    purlis_core::unsteered!();
    let lines = example();
    let read = [
        &lines.marked,
        &lines.moved,
        &lines.branch,
        &lines.removed,
        &lines.deleted,
    ];
    for (text, line) in EXAMPLE_LINES.iter().zip(read) {
        assert_eq!(serde_json::to_string(line).unwrap(), *text, "byte for byte");
    }
    assert_eq!(
        read.map(|line| line.step.kind()),
        [
            StepKind::Marked,
            StepKind::Moved,
            StepKind::Branch,
            StepKind::Removed,
            StepKind::Deleted
        ]
    );
    let Step::Moved(moved) = &lines.moved.step else {
        unreachable!()
    };
    assert_eq!(
        moved.manifest,
        Digests {
            tree: "sha256:ab".to_owned(),
            record: "sha256:cd".to_owned()
        }
    );

    // Written through the real records, the file is the example, line for line.
    let (s, _) = state();
    let Step::Marked(marked) = &lines.marked.step else {
        unreachable!()
    };
    let mark = Mark {
        id: MARK.parse().unwrap(),
        folder: marked.folder(),
    };
    for line in read {
        s.records.step(&mark, line.step.clone()).unwrap();
    }
    let file = std::fs::read_to_string(s.records.file_of(mark.id)).unwrap();
    assert_eq!(file, format!("{}\n", EXAMPLE_LINES.join("\n")));

    // Every other kind.
    let other = folder("fix-other");
    let others = [
        Step::Released {
            ts: TS.to_owned(),
            why: "a chat started in it meanwhile".to_owned(),
        },
        Step::SetAside {
            ts: TS.to_owned(),
            at: Place {
                at: PlaceRoot::Project,
                path: "trash/01J/fix-other".to_owned(),
            },
            why: SetAsideWhy::CouldNotFinish(FailWhy::NoPermission("denied".to_owned())),
        },
        Step::InPlace { ts: TS.to_owned() },
        Step::Deleting { ts: TS.to_owned() },
        Step::Emptied {
            ts: TS.to_owned(),
            bytes: 7,
        },
        Step::ForwardFailed {
            ts: TS.to_owned(),
            why: FailWhy::DiskFull,
        },
        Step::DeleteAsked { ts: TS.to_owned() },
        Step::Branch {
            fate: BranchOutcome::Kept,
            why: Some("its base has changed it since".to_owned()),
        },
    ];
    let id: ulid::Ulid = "01JDQ8Z2X5M3N4P6Q7R8S9T0VX".parse().unwrap();
    let removal = Mark {
        id,
        folder: other.clone(),
    };
    let clearing = Mark {
        id: "01JDQ8Z2X5M3N4P6Q7R8S9T0VY".parse().unwrap(),
        folder: other.clone(),
    };
    let first = super::marked(&removal, 1);
    s.records.step(&removal, first.clone()).unwrap();
    for step in &others {
        s.records.step(&removal, step.clone()).unwrap();
    }
    let clearing_steps = [
        Step::Clearing {
            ts: TS.to_owned(),
            ws: other.ws.clone(),
            repo: other.repo.clone(),
            piece: other.piece.clone(),
        },
        Step::ClearingEntry {
            path: "target".to_owned(),
            dev: 1,
            ino: 2,
        },
        Step::Cleared {
            ts: TS.to_owned(),
            bytes: 9,
        },
    ];
    for step in &clearing_steps {
        s.records.step(&clearing, step.clone()).unwrap();
    }
    let lines_of = |mark: &Mark| match s.records.read(mark.id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines,
        other => panic!("{other:?}"),
    };
    let written: Vec<Step> = std::iter::once(first).chain(others).collect();
    for (lines, steps, mark) in [
        (lines_of(&removal), written, &removal),
        (lines_of(&clearing), clearing_steps.to_vec(), &clearing),
    ] {
        assert_eq!(
            lines,
            steps
                .into_iter()
                .map(|step| IntentLine {
                    v: 1,
                    mark: mark.id,
                    step
                })
                .collect::<Vec<_>>()
        );
        for line in lines {
            let text = serde_json::to_string(&line).unwrap();
            assert_eq!(serde_json::from_str::<IntentLine>(&text).unwrap(), line);
        }
    }
}
