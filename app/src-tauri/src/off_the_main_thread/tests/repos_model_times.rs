// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`repos_model`'s answer time on the 168-folder fixture** (R-279, gap C-13): evidence
//! against ADR 0086 2026-11-27's row L17 (window reads p50 under 50 ms, p99 under 200 ms),
//! which is evidence only. Nothing in the window asks `repos_model` before V3 and X1, so
//! `felt.bench.ts` cannot measure it yet; this asks it as the window would, through the door,
//! once the open sweep has read every folder. Timed on the real clock, so it is ignored in CI
//! and run by hand:
//!
//! ```text
//! cargo test -p purlis-app --lib -- --ignored repos_model_answers_within_l17_on_the_168_folder_fixture --nocapture
//! ```

use std::time::{Duration, Instant};

use crate::reposmodel::tests as model;

/// How many asks are timed, after as many again uncounted.
const ASKS: usize = 1_000;

#[test]
#[ignore = "timed on the real clock: evidence for R-279, run by hand"]
fn repos_model_answers_within_l17_on_the_168_folder_fixture() {
    // V2.2's fixture's shape: 120 folders of one repo and 48 of another.
    let names = |n: usize| (0..n).map(|i| format!("b{i:03}")).collect::<Vec<_>>();
    let (purlis, web) = (names(120), names(48));
    let (purlis, web): (Vec<&str>, Vec<&str>) = (
        purlis.iter().map(String::as_str).collect(),
        web.iter().map(String::as_str).collect(),
    );
    let project = model::a_project_of(&[("purlis", &purlis), ("web", &web)]);
    let (clock, scope) = (model::a_clock(), model::a_scope());
    let planes = model::sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let app = model::an_app(planes);
    clock.until_waiting(1);
    let first = model::asked(&app, &plane);
    let rows: usize = first.workspaces[0]
        .repos
        .iter()
        .map(|repo| repo.folders.len())
        .sum();
    assert_eq!(rows, 168, "{first:#?}");

    for _ in 0..ASKS {
        model::asked(&app, &plane);
    }
    let mut took: Vec<Duration> = (0..ASKS)
        .map(|_| {
            let began = Instant::now();
            model::asked(&app, &plane);
            began.elapsed()
        })
        .collect();
    took.sort_unstable();
    let at = |q: f64| took[((took.len() as f64 * q).ceil() as usize).saturating_sub(1)];
    let (p50, p99, max) = (at(0.50), at(0.99), took[took.len() - 1]);
    println!(
        "repos_model, 168 folders, {ASKS} asks through the door: p50 {p50:?}, p99 {p99:?}, \
         max {max:?}"
    );
    assert!(p50 < Duration::from_millis(50), "p50 {p50:?}");
    assert!(p99 < Duration::from_millis(200), "p99 {p99:?}");
    drop(project.dir);
}
