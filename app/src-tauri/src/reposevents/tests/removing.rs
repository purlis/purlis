// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An open removal mark reaches the Repos view** (#8803, R-033, R-301): a mark taken on a
//! folder is heard as it starts, so `repos_model` reads its row Removing, in no count and with
//! its bytes out of the totals, and one event carries the row; when the mark ends `released`,
//! the row reads as it did before, and its bytes are back. Nothing polls: the mark's own line
//! tells the project's holder. Every timed case runs on the shared `VirtualClock` (R-606).

use std::sync::{Arc, Mutex};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::reposmodel::{FolderState, ReposModel};
use purlis_core::sweep::{Because, Removal};

use super::{FourKib, Open, Sent, after_the_run, model, row_of, upserted};
use crate::planes::Planes;
use crate::reposevents::Emitter;

/// `alpha`'s totals and counts, as `(bytes, finished_can_go, finished)`.
fn tallied(model: &ReposModel) -> (Option<f64>, u32, u32) {
    let alpha = model
        .workspaces
        .iter()
        .find(|ws| ws.workspace == "alpha")
        .expect("alpha");
    (
        alpha.totals.bytes,
        alpha.counts.finished_can_go,
        alpha.counts.finished,
    )
}

#[test]
fn a_mark_reads_removing_with_its_bytes_out_and_its_release_reads_as_before() {
    let project = model::a_project_of(&[("api", &["one", "two"])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let data = tempfile::tempdir().expect("a data home");
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_measuring(
            Arc::clone(&clock) as _,
            model::a_scope(),
            // The app state its marks are written to, as the app's own sweeper's is.
            purlis_core::appstate::made(&project.root).expect("its app state"),
            Some(Arc::new(Open(Arc::new(Mutex::new(OpenChats::nobody()))))),
            crate::sweeper::Measuring {
                measure: Arc::new(FourKib),
                // No disk: free space, read every minute where there is one, is D3's.
                volume: Arc::new(purlis_core::measure::Volumes::new()),
                shown: purlis_core::measure::worker::Shown::new(),
                data: Some(data.path().to_owned()),
            },
            Some(sent.sends()),
        ));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let root = held.root().to_path_buf();
    // The open sweep's listing and answers, and the measure worker's batch.
    after_the_run(&planes, &plane, &clock, 3);
    let proposed = FolderState::Finished(Removal::Proposed(Because::NotChosenYet));
    let before = crate::reposmodel::of_held(&held);
    assert_eq!(
        row_of(&before, "one").map(|row| row.state.clone()),
        Some(proposed.clone())
    );
    assert_eq!(tallied(&before), (Some(8192.0), 2, 2), "both measured");
    let events = sent.of(&plane).len();

    // The person's Remove takes its mark, as the terminal's and a chat's brokered one do.
    let now = jiff::Timestamp::from_second(1_764_000_100).expect("a time");
    let marking = purlis_core::prune::mark_removal(
        &root,
        &purlis_core::sweep::Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "one".to_owned(),
        },
        false,
        false,
        &purlis_core::pieces::Who::here(None, None, None),
        now,
    )
    .expect("marked")
    .expect("recorded");
    // Its line hands the workspace to the sweeper, which reads its marks and tells the model:
    // nothing waits for a poll.
    after_the_run(&planes, &plane, &clock, 4);

    let removing = crate::reposmodel::of_held(&held);
    assert_eq!(
        row_of(&removing, "one").map(|row| row.state.clone()),
        Some(FolderState::Removing { by_you: true }),
        "{removing:#?}"
    );
    assert_eq!(
        tallied(&removing),
        (Some(4096.0), 1, 1),
        "its bytes are out of the totals, and it is in no count"
    );
    let sent_now = sent.of(&plane);
    assert_eq!(sent_now.len(), events + 1, "one event: {sent_now:#?}");
    assert_eq!(
        upserted(sent_now.last().expect("an event")),
        [(
            Some("one".to_owned()),
            FolderState::Removing { by_you: true }
        )]
    );

    // Its folder is still at its place: the mark ends `released`.
    marking.ended(&root, false, now).expect("released");
    after_the_run(&planes, &plane, &clock, 5);

    let after = crate::reposmodel::of_held(&held);
    assert_eq!(
        row_of(&after, "one").map(|row| row.state.clone()),
        Some(proposed.clone()),
        "it reads as it did before the mark"
    );
    assert_eq!(
        tallied(&after),
        (Some(8192.0), 2, 2),
        "and its bytes are back"
    );
    let sent_now = sent.of(&plane);
    assert_eq!(sent_now.len(), events + 2, "one event: {sent_now:#?}");
    assert_eq!(
        held.with_repos_events(Emitter::told),
        Some(5),
        "each of the mark's start and end told the model once"
    );
    assert_eq!(
        upserted(sent_now.last().expect("an event")),
        [(Some("one".to_owned()), proposed)]
    );
    drop(held);
    drop(planes);
    drop(project.dir);
}
