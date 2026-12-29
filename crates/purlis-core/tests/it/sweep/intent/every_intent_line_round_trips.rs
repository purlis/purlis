// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every line kind of the intent record round-trips** (R-103): design §3.4's five example
//! lines byte for byte, and, written through the real records, the file holds exactly them; each
//! other kind, written and read back, is what was written.

use purlis_core::sweep::intent::MarkFile;
use purlis_core::sweep::{
    BranchOutcome, ClearedBecause, ClearingLine, Digests, FailWhy, InPlace, IntentLine, LastCommit,
    Mark, Place, PlaceRoot, Records, SetAsideWhy, Step, StepKind,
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
        Step::SetAside {
            ts: TS.to_owned(),
            at: Place {
                at: PlaceRoot::Plane,
                path: "alpha/.worktrees/api/fix-other".to_owned(),
            },
            why: SetAsideWhy::ChangedAfterRemoval,
        },
        Step::SetAside {
            ts: TS.to_owned(),
            at: Place {
                at: PlaceRoot::State,
                path: "trash/01J/fix-other".to_owned(),
            },
            why: SetAsideWhy::CouldNotPutBack(FailWhy::PlaceTaken("/a/b".to_owned())),
        },
        Step::SetAside {
            ts: TS.to_owned(),
            at: Place {
                at: PlaceRoot::State,
                path: "trash/01J/fix-other".to_owned(),
            },
            why: SetAsideWhy::CouldNotDelete(FailWhy::InUse),
        },
        Step::SetAside {
            ts: TS.to_owned(),
            at: Place {
                at: PlaceRoot::State,
                path: "trash/01J/fix-other".to_owned(),
            },
            why: SetAsideWhy::Unreadable,
        },
        Step::SetAside {
            ts: TS.to_owned(),
            at: Place {
                at: PlaceRoot::State,
                path: "trash/01J/fix-other".to_owned(),
            },
            why: SetAsideWhy::Unexpected,
        },
        Step::InPlace(Box::new(InPlace {
            ts: TS.to_owned(),
            dev: 16_777_231,
            ino: 99,
            manifest: Digests {
                tree: "sha256:aa".to_owned(),
                record: "sha256:bb".to_owned(),
            },
            entries: 12,
        })),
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
            line: Some(Box::new(ClearingLine {
                because: ClearedBecause::Pressure,
                branch: "fix/cache".to_owned(),
                base: "main".to_owned(),
                title: None,
                last_commit: LastCommit {
                    sha: "ab12".to_owned(),
                    subject: "Probe the cache".to_owned(),
                    at: TS.to_owned(),
                },
                trigger: "pr_merge_seen".to_owned(),
                trigger_request: Some(12),
            })),
        },
        Step::ClearingEntry {
            path: "target".to_owned(),
            dev: 1,
            ino: 2,
            bytes: Some(9),
            in_place: false,
        },
        Step::ClearingEntry {
            path: "app/dist".to_owned(),
            dev: 1,
            ino: 3,
            bytes: None,
            in_place: true,
        },
        Step::Cleared {
            ts: TS.to_owned(),
            bytes: 9,
        },
    ];
    for step in &clearing_steps {
        s.records.step(&clearing, step.clone()).unwrap();
    }
    // The lines as they were written before #8206's fields: each still reads, and is written
    // the same.
    for line in [
        r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VY","step":"clearing","ts":"t","ws":"alpha","repo":"api","piece":"one"}"#,
        r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VY","step":"clearing_entry","path":"target","dev":1,"ino":2}"#,
        r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VY","step":"cleared","ts":"t","bytes":9}"#,
    ] {
        let read = serde_json::from_str::<IntentLine>(line).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), line);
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

    #[cfg(unix)]
    written_by_a_run();
}

/// **`moved` and `set_aside` as a run through the trash writes them** (A3b.2, R-103's later
/// part), to the real records: `moved` with both digests, the count, the device, the inode and
/// its place; `set_aside` with its place and why. Each line in the file reads back as written.
#[cfg(unix)]
fn written_by_a_run() {
    use purlis_core::sweep::intent::StateRecords;

    use super::super::manifest::plane_and_folder;
    use super::super::trash_path::{Bench, Scripted, removed_by_you};

    let read_back = |records: &StateRecords, bench: &Bench| -> Vec<IntentLine> {
        let ids: Vec<ulid::Ulid> = std::fs::read_dir(bench.state.join("removing"))
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".jsonl")?.parse().ok())
            .collect();
        assert_eq!(ids.len(), 1, "one mark");
        let text = std::fs::read_to_string(records.file_of(ids[0])).unwrap();
        let lines: Vec<IntentLine> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        for (line, text) in lines.iter().zip(text.lines()) {
            assert_eq!(serde_json::to_string(line).unwrap(), text, "round-trips");
        }
        match records.read(ids[0]).unwrap() {
            Some(MarkFile::Lines(read)) => assert_eq!(read, lines),
            other => panic!("{other:?}"),
        }
        lines
    };

    // A whole removal: its `moved`.
    let (f, _) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default());
    let records = StateRecords::at(&bench.state)
        .with_project(&bench.project_state)
        .with_plane(&bench.plane);
    let (swept, said) = removed_by_you(&f, "done", &records, &bench);
    assert_eq!(swept.removed.len(), 1, "{said:?} {swept:?}");
    let lines = read_back(&records, &bench);
    let Some(Step::Moved(moved)) = lines
        .iter()
        .map(|l| &l.step)
        .find(|s| s.kind() == StepKind::Moved)
    else {
        panic!("no moved: {lines:?}");
    };
    assert_eq!(
        moved.trash,
        Place {
            at: PlaceRoot::State,
            path: format!("trash/{}/done", lines[0].mark),
        }
    );
    assert!(moved.manifest.tree.starts_with("sha256:"), "{moved:?}");
    assert!(moved.manifest.record.starts_with("sha256:"), "{moved:?}");
    assert!(
        moved.entries > 0 && moved.dev > 0 && moved.ino > 0,
        "{moved:?}"
    );

    // A rename back that fails: its `set_aside`.
    let (f, _) = plane_and_folder("done");
    let bench = Bench::new(
        &f,
        Scripted::default()
            .after(|entry| std::fs::write(entry.join("late.md"), "new\n").unwrap())
            .back_fails(),
    );
    let records = StateRecords::at(&bench.state)
        .with_project(&bench.project_state)
        .with_plane(&bench.plane);
    removed_by_you(&f, "done", &records, &bench);
    let lines = read_back(&records, &bench);
    let Some(Step::SetAside { at, why, .. }) = lines.last().map(|l| &l.step) else {
        panic!("not set aside: {lines:?}");
    };
    assert_eq!(
        *at,
        Place {
            at: PlaceRoot::State,
            path: format!("trash/{}/done", lines[0].mark),
        }
    );
    assert!(
        matches!(why, SetAsideWhy::CouldNotPutBack(FailWhy::NoPermission(_))),
        "{why:?}"
    );
}
