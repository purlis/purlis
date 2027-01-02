// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-124: `folder_reveal` takes a mark, and every path comes from it** (A4.3, #8160; design
//! §7.3, #9115's Reveal rule). The command's handler hands the file manager the place the
//! core's held walk reached from the mark of the project's own records; a mark of another
//! workspace, one not set aside, or anything not a ULID is refused, and nothing is shown.

use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{
    BranchFate, FailWhy, Folder, LastCommit, Mark, Marked, Place, PlaceRoot, Records, RemovedWhy,
    SetAsideWhy, Step, Trigger, Writer,
};

const TS: &str = "2026-12-06T05:00:00Z";

fn mark(piece: &str, n: u128) -> Mark {
    Mark {
        id: ulid::Ulid::from_parts(1_764_000_000_000, n),
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        },
    }
}

fn marked(mark: &Mark) -> Step {
    Step::Marked(Box::new(Marked {
        ts: TS.to_owned(),
        ws: mark.folder.ws.clone(),
        repo: mark.folder.repo.clone(),
        piece: mark.folder.piece.clone(),
        branch: mark.folder.piece.clone(),
        judged_tip: "9f31e19d0c2b".to_owned(),
        upstream: Default::default(),
        base: "main".to_owned(),
        fate: BranchFate::Kept,
        last_commit: LastCommit {
            sha: "9f31e19d0c2b".to_owned(),
            subject: "one".to_owned(),
            at: TS.to_owned(),
        },
        checkout_bytes: 0,
        why: RemovedWhy::OnBase,
        trigger: Trigger::You,
        title: None,
        by: "you".to_owned(),
        writer: Writer { pid: 1 },
    }))
}

#[test]
fn folder_reveal_shows_the_place_the_mark_names_and_nothing_else() {
    let project = crate::reposmodel::tests::a_project_of(&[]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let entry_at = |one: &Mark| format!("trash/{}/{}", one.id, one.folder.piece);
    let records = StateRecords::reading(&state, &project.root);

    let aside = mark("one", 1);
    std::fs::create_dir_all(state.join(entry_at(&aside))).unwrap();
    records.step(&aside, marked(&aside)).unwrap();
    records
        .step(
            &aside,
            Step::SetAside {
                ts: TS.to_owned(),
                at: Place {
                    at: PlaceRoot::State,
                    path: entry_at(&aside),
                },
                why: SetAsideWhy::CouldNotPutBack(FailWhy::InUse),
            },
        )
        .unwrap();
    let removing = mark("two", 2);
    records.step(&removing, marked(&removing)).unwrap();

    let mut shown = Vec::new();
    super::revealed(&project.root, "alpha", &aside.id.to_string(), |path| {
        shown.push(path.to_path_buf());
        Ok(())
    })
    .expect("a standing set-aside mark of alpha is shown");
    // The path handed over is the held folder's canonical one (the opener's own would be).
    let there = std::fs::canonicalize(state.join(entry_at(&aside))).unwrap();
    assert_eq!(shown, [there]);

    for (ws, asked) in [
        ("beta", aside.id.to_string()),
        ("alpha", removing.id.to_string()),
        ("alpha", state.join(entry_at(&aside)).display().to_string()),
    ] {
        let refused = super::revealed(&project.root, ws, &asked, |path| {
            panic!("{ws} {asked}: nothing is shown, yet {path:?} was")
        });
        assert!(refused.is_err(), "{ws} {asked}: refused");
    }

    // A failed reveal is the system's sentence, carried to the window.
    assert_eq!(
        super::revealed(&project.root, "alpha", &aside.id.to_string(), |_| Err(
            "no file manager".to_owned()
        )),
        Err("no file manager".to_owned())
    );
}
