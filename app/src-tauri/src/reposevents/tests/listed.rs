// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A confirm list's sizes are the measure worker's** (F2.2, R-248, D22.3): one figure a
//! folder, as `du` counts it, from the model the Repos view draws.

use std::sync::{Arc, Mutex};

use purlis_core::dispatchplace::OpenChats;

use super::{FourKib, Open, Sent, after_the_run, model};
use crate::planes::Planes;

#[test]
fn a_confirm_list_row_shows_the_du_figure() {
    let project = model::a_project_of(&[("api", &["one", "two"])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let data = tempfile::tempdir().expect("a data home");
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_measuring(
            Arc::clone(&clock) as _,
            model::a_scope(),
            project.state.clone(),
            Some(Arc::new(Open(Arc::new(Mutex::new(OpenChats::nobody()))))),
            crate::sweeper::Measuring {
                measure: Arc::new(FourKib),
                volume: Arc::new(purlis_core::measure::Volumes::new()),
                shown: purlis_core::measure::worker::Shown::new(),
                data: Some(data.path().to_owned()),
            },
            Some(sent.sends()),
        ));
    let plane = planes.open(&project.root);
    // The open sweep's listing and answers, and the measure worker's batch.
    after_the_run(&planes, &plane, &clock, 3);
    let app = model::an_app(planes);

    // `du` answers 4 KiB for each: that figure, in both lists, and their sum.
    let ids = [model::id_of("api", "one"), model::id_of("api", "two")];
    for list in [
        model::folders_preview(&app, &plane, &ids),
        model::proposal_preview(&app, &plane),
    ] {
        let each: Vec<Option<f64>> = list.goes.iter().map(|one| one.bytes).collect();
        assert_eq!(each, [Some(4096.0), Some(4096.0)], "{list:#?}");
        assert_eq!((list.bytes, list.unmeasured), (8192.0, 0));
    }
    drop(project.dir);
}
