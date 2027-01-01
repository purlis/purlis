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

/// `mark` set aside at `place`, whose folder is made.
fn set_aside(records: &StateRecords, one: &Mark, place: Place, folder: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt as _;

    std::fs::create_dir_all(folder).unwrap();
    // The trash is this user's alone, as purlis makes it.
    if let Some(trash) = folder.ancestors().find(|at| at.ends_with("trash")) {
        std::fs::set_permissions(trash, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    records.step(one, marked(one)).unwrap();
    let aside = Step::SetAside {
        ts: TS.to_owned(),
        at: place,
        why: SetAsideWhy::ChangedAfterRemoval,
    };
    records.step(one, aside).unwrap();
}

#[test]
fn reveal_opens_the_set_aside_entry_s_own_path() {
    // R-124: an entry in the trash, and a folder set aside where it stands. The mark's id is the
    // notice's own.
    let project = crate::reposmodel::tests::a_project_of(&[]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let records = StateRecords::reading(&state, &project.root);
    let (trashed, standing) = (mark("one", 1), mark("two", 2));
    let entry = format!("trash/{}/one", trashed.id);
    let below = "workspaces/alpha/.worktrees/api/two";
    let places = [
        (
            &trashed,
            PlaceRoot::State,
            entry.as_str(),
            state.join(&entry),
        ),
        (&standing, PlaceRoot::Plane, below, project.root.join(below)),
    ];
    for (one, at, path, folder) in &places {
        let place = Place {
            at: *at,
            path: (*path).to_owned(),
        };
        set_aside(&records, one, place, folder);
    }

    let notices = records.set_aside_notices_of(&["alpha"]).unwrap();
    let marks: Vec<&str> = notices.iter().map(|one| one.mark.as_str()).collect();
    assert_eq!(marks, [trashed.id.to_string(), standing.id.to_string()]);
    for (notice, (.., folder)) in notices.iter().zip(&places) {
        let mut shown = Vec::new();
        super::revealed(&project.root, &notice.ws, &notice.mark, |path| {
            shown.push(path.to_path_buf());
            Ok(())
        })
        .expect("shown");
        assert_eq!(shown, [std::fs::canonicalize(folder).unwrap()]);
    }
}

#[test]
fn the_set_aside_commands_take_only_a_mark_of_their_workspace() {
    use tauri::async_runtime::block_on;

    use crate::planes::Planes;

    let project = crate::reposmodel::tests::a_project_of(&[]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let records = StateRecords::reading(&state, &project.root);
    let aside = mark("one", 1);
    let entry = format!("trash/{}/one", aside.id);
    let place = Place {
        at: PlaceRoot::State,
        path: entry.clone(),
    };
    set_aside(&records, &aside, place, &state.join(&entry));
    let removing = mark("two", 2);
    records.step(&removing, marked(&removing)).unwrap();

    let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None);
    let plane = planes.open(&project.root);
    let each = |ws: &str, mark: &str| -> [(&str, Result<(), String>); 4] {
        let named = || (ws.to_owned(), mark.to_owned());
        let act = |act| {
            let hand = super::handed(&planes, crate::windows::MAIN, &plane, named(), act)?;
            block_on(crate::answer("folder_put_back", "a test", hand)).map(|_| ())
        };
        let asked = || {
            let (ws, mark) = named();
            let asked = super::asked(&planes, &plane, ws, mark)?;
            block_on(crate::answer("set_aside_delete_question", "a test", asked)).map(|_| ())
        };
        let seen = "sha256:0".to_owned();
        [
            ("folder_put_back", act(super::SetAsideAct::PutBack)),
            ("set_aside_delete", act(super::SetAsideAct::Delete { seen })),
            ("set_aside_delete_question", asked()),
            (
                "folder_reveal",
                super::revealed(&project.root, ws, mark, |_| Ok(())),
            ),
        ]
    };

    let (there, other) = (aside.id.to_string(), removing.id.to_string());
    let path = state.join(&entry).display().to_string();
    for (ws, mark) in [
        ("alpha", "not-a-ulid"),
        ("alpha", path.as_str()),
        ("beta", there.as_str()),
        ("alpha", other.as_str()),
    ] {
        for (command, said) in each(ws, mark) {
            let said = said.expect_err(command);
            if command != "folder_reveal" {
                let none = format!("purlis has no folder set aside as {mark} in {ws}.");
                assert_eq!(said, none, "{command}");
            }
        }
    }
    // The control: a standing mark of its workspace is taken, and stopped only by what this
    // project lacks here, a sweeper and a walk.
    let [back, deleted, asked, revealed] = each("alpha", &there);
    assert_eq!(back.1, Err(crate::foldersapply::NO_SWEEPER.to_owned()));
    assert_eq!(deleted.1, Err(crate::foldersapply::NO_SWEEPER.to_owned()));
    let not_read = "purlis has not read all of this folder yet. Try again in a moment.";
    assert_eq!(asked.1, Err(not_read.to_owned()));
    assert_eq!(revealed.1, Ok(()));
    assert!(state.join(&entry).is_dir(), "nothing was touched");

    // None of them takes a path: these are all the arguments each has.
    let source = include_str!("../setaside.rs");
    for command in [
        "folder_put_back",
        "set_aside_delete",
        "set_aside_delete_question",
        "folder_reveal",
    ] {
        let (_, after) = source
            .split_once(&format!("pub async fn {command}("))
            .expect("the command");
        let (taken, _) = after.split_once("\n) ->").expect("its arguments");
        for argument in taken.lines().filter(|line| !line.trim().is_empty()) {
            let (name, _) = argument.trim().split_once(':').expect("an argument");
            let known = ["app", "planes", "window", "plane", "ws", "mark", "seen"];
            assert!(known.contains(&name), "{command} takes {name}");
        }
    }
}
