// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-169: the retention pass touches only the files it names** (design §3.6, H-9): it deletes a
//! mark's own files by their names and a month's file by its month, and never lists a folder to
//! remove what it does not know. A file another part of purlis, or a person, keeps beside them is
//! there after the pass, one named for an expired mark among them.

use purlis_core::sweep::{Records as _, Step, Trigger};

use super::{Bench, DAY, START, files_in, marked, time};

#[test]
fn the_retention_pass_touches_only_the_files_it_names() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.settled();
    let born = START - 90 * DAY;
    let mark = super::mark(&b.f.ws, "done", born, 1);
    let records = b.records();
    records.step(&mark, marked(&mark)).unwrap();
    records
        .step(
            &mark,
            Step::Released {
                ts: time(born).to_string(),
                why: "a chat opened in it".to_owned(),
            },
        )
        .unwrap();
    let month = b.removed_line(born, 2);

    let app_state = b.state.parent().unwrap().to_path_buf();
    let sizes = app_state
        .parent()
        .unwrap()
        .join("folder-sizes")
        .join(b.state.file_name().unwrap());
    let removing = b.state.join("removing");
    let removed = b.state.join("removed-folders").join(&b.f.ws);
    let trash = b.state.join("trash");
    let id = mark.id;
    let foreign = [
        removing.join("notes.txt"),
        removing.join(format!("{id}.jsonl.bak")),
        removing.join(format!("{id}.extra")),
        removing.join(format!("{}.extra", ulid::Ulid::from_parts(born, 9))),
        removing.join("open").join("notes.txt"),
        removed.join("2020-01.jsonl.bak"),
        removed.join("2020-1.jsonl"),
        removed.join("notes.txt"),
        b.state.join("removed-folders").join("notes.txt"),
        sizes.join("notes.txt"),
        trash.join(format!("{id}.manifest.bak")),
        b.state.join("notes.txt"),
        b.state.join("reserve"),
        b.state.join("sweep-consent.json"),
    ];
    for file in &foreign {
        purlis_same_user::PrivateDirectory::open(file.parent().unwrap()).unwrap();
        std::fs::write(file, "kept by something else").unwrap();
    }

    b.run_after(DAY);

    assert!(!month.exists(), "the pass ran: an old month's file is gone");
    assert!(!records.file_of(id).exists(), "and an ended mark's");
    let after = files_in(app_state.parent().unwrap());
    for file in &foreign {
        assert!(after.contains_key(file), "{} went", file.display());
    }
}

#[test]
fn broken_unnamed_the_retention_pass_touches_only_the_files_it_names() {
    purlis_core::sweep::broken::now("unnamed");
    the_retention_pass_touches_only_the_files_it_names();
}
