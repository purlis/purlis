// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-628: the model lists every standing set-aside mark** (A4.2b, #8160; D24.6, D25.5). Until
//! X1 mounts Repos, `ReposModel.set_aside_notices` is the window's one feed of a set-aside
//! folder: each standing set-aside mark with its sentence and path, read from the marks, never
//! from what one recovery did. It is read at project open, when an intent record changes, and
//! when the app reaps a deleting child, whose lines no run of this app wrote and which tells no
//! one. A change sends the model's event; a settled mark leaves the list. Every timed case
//! runs on the shared `VirtualClock` (R-606).

use std::path::Path;
use std::sync::{Arc, Mutex};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::reposmodel::{ReposModel, SetAsideNotice};
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{
    BranchFate, FailWhy, Folder, LastCommit, Mark, Marked, Place, PlaceRoot, Records, RemovedWhy,
    SetAsideWhy, Step, Trigger, Writer,
};

use super::{Open, Sent, after_the_run, model};
use crate::planes::Planes;
use crate::reposevents::Emitter;

const TS: &str = "2026-11-29T09:20:00Z";

/// A mark of `alpha`'s `api` folder `piece`, its id `n` at a fixed millisecond.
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

/// `mark` set aside for `why` at its entry in `state`'s trash, which is made.
fn set_aside(state: &Path, mark: &Mark, why: SetAsideWhy) -> Step {
    let at = format!("trash/{}/{}", mark.id, mark.folder.piece);
    std::fs::create_dir_all(state.join(&at)).expect("its entry");
    Step::SetAside {
        ts: TS.to_owned(),
        at: Place {
            at: PlaceRoot::State,
            path: at,
        },
        why,
    }
}

/// The notice `mark` reads with `sentence`, its entry in `state`'s trash.
fn notice(state: &Path, mark: &Mark, sentence: &str) -> SetAsideNotice {
    let path = state
        .join(format!("trash/{}/{}", mark.id, mark.folder.piece))
        .display()
        .to_string();
    SetAsideNotice {
        mark: mark.id.to_string(),
        ws: "alpha".to_owned(),
        sentence: format!("{sentence} It is at `{path}`."),
        path,
    }
}

const PUT_BACK: &str = "purlis moved this folder aside and could not finish: something has files \
                        open in it.";
const CHANGED: &str = "purlis kept this folder aside: files changed while it was being removed.";

fn listed(model: &ReposModel) -> Vec<String> {
    model
        .set_aside_notices
        .iter()
        .map(|notice| notice.mark.clone())
        .collect()
}

#[test]
fn the_model_lists_every_standing_set_aside_mark() {
    let project = model::a_project_of(&[("api", &["one", "two", "three"])]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let project_state = purlis_core::names::state(&project.root);
    // The deleting child's records, another process's, which tell no one.
    let untold = || {
        StateRecords::at(&state)
            .with_project(&project_state)
            .telling_no_one()
    };

    // An earlier session set one aside: it could not be put back.
    let earlier = mark("one", 1);
    let records = untold();
    records.step(&earlier, marked(&earlier)).unwrap();
    records
        .step(
            &earlier,
            set_aside(
                &state,
                &earlier,
                SetAsideWhy::CouldNotPutBack(FailWhy::InUse),
            ),
        )
        .unwrap();

    let (clock, sent) = (model::a_clock(), Sent::default());
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_telling(
            Arc::clone(&clock) as _,
            model::a_scope(),
            state.clone(),
            Some(Arc::new(Open(Arc::new(Mutex::new(OpenChats::nobody()))))),
            sent.sends(),
        ));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    // Records a run of this app writes, which tell whoever holds the project, by its root.
    let root = held.root().to_path_buf();
    let told = || {
        StateRecords::at(&state)
            .with_project(&project_state)
            .with_plane(&root)
    };
    // The marks read as the run begins, its listing and its answers.
    after_the_run(&planes, &plane, &clock, 3);
    let opened = crate::reposmodel::of_held(&held);
    assert_eq!(
        opened.set_aside_notices,
        [notice(&state, &earlier, PUT_BACK)],
        "an earlier session's, at project open: {opened:#?}"
    );

    // A run of this app sets one aside: its line tells the project's holder.
    let by_a_run = mark("two", 2);
    untold().step(&by_a_run, marked(&by_a_run)).unwrap();
    told()
        .step(
            &by_a_run,
            set_aside(
                &state,
                &by_a_run,
                SetAsideWhy::CouldNotPutBack(FailWhy::InUse),
            ),
        )
        .unwrap();
    after_the_run(&planes, &plane, &clock, 4);
    let after_run = crate::reposmodel::of_held(&held);
    assert_eq!(
        listed(&after_run),
        [earlier.id.to_string(), by_a_run.id.to_string()]
    );
    let last = sent.of(&plane).last().cloned().expect("an event");
    assert_eq!(
        listed(&last.head),
        listed(&after_run),
        "the event carries it"
    );

    // The deleting child sets its entry aside after `removed`: nothing is told until the app
    // reaps it.
    let by_the_child = mark("three", 3);
    let child = untold();
    child.step(&by_the_child, marked(&by_the_child)).unwrap();
    child
        .step(&by_the_child, Step::Removed { ts: TS.to_owned() })
        .unwrap();
    child
        .step(
            &by_the_child,
            set_aside(&state, &by_the_child, SetAsideWhy::ChangedAfterRemoval),
        )
        .unwrap();
    let events = sent.of(&plane).len();
    assert!(
        !listed(&crate::reposmodel::of_held(&held)).contains(&by_the_child.id.to_string()),
        "nothing is told until the app reaps it"
    );
    held.deleting_child_reaped();
    after_the_run(&planes, &plane, &clock, 5);
    let reaped = crate::reposmodel::of_held(&held);
    assert_eq!(
        reaped.set_aside_notices.last(),
        Some(&notice(&state, &by_the_child, CHANGED)),
        "the child's, once it is reaped"
    );
    assert_eq!(sent.of(&plane).len(), events + 1, "one event");
    assert_eq!(
        listed(&sent.of(&plane).last().expect("an event").head),
        listed(&reaped)
    );

    // A settled mark leaves the list (R-629 ends it `deleted`).
    told()
        .step(
            &by_a_run,
            Step::Deleted {
                ts: TS.to_owned(),
                bytes: 0,
            },
        )
        .unwrap();
    after_the_run(&planes, &plane, &clock, 6);
    assert_eq!(
        listed(&crate::reposmodel::of_held(&held)),
        [earlier.id.to_string(), by_the_child.id.to_string()]
    );
    assert_eq!(held.with_repos_events(Emitter::told), Some(6));
    drop(held);
    drop(planes);
    drop(project.dir);
}
