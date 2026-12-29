// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! On an SSH host the machine is a person's: only the project copies purlis keeps in its data
//! home are looked at. A project of the person's own, a link to it from the projects folder, and
//! a folder there that is no project's keep everything, on a disk under its floor.

use super::{Bench, a_project, has_its_target};
use crate::sweep::cut;

#[test]
fn nothing_outside_the_runners_own_project_copies_is_read_or_cleared() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 400);
    let ours = bench.built("one", 1);
    let projects = bench.root.join("data/projects");

    let theirs = a_project(&bench.elsewhere().join("theirs"));
    let own = cut(&theirs, "work", "api", "own");
    bench.output(&own.join("target"), 50);
    std::os::unix::fs::symlink(&theirs, projects.join("01J9PRJCT00000000000000001")).unwrap();
    let not_a_project = a_project(&projects.join("scratch"));
    let scratch = cut(&not_a_project, "work", "api", "scratch");
    bench.output(&scratch.join("target"), 50);
    // The host knows an ended chat there: even so.
    for at in [&own, &scratch] {
        bench.knows("a", at, true);
    }

    bench.look(100_000);

    assert!(!ours.join("target").exists(), "it does clear its own");
    assert!(has_its_target(&own), "a person's own clone");
    assert!(has_its_target(&scratch), "a folder that is no project's");
    let copy = &bench.plane;
    let measured = bench.disk.measured.lock().unwrap();
    assert!(!measured.is_empty());
    assert!(
        measured.iter().all(|path| path.starts_with(copy)),
        "{measured:?}"
    );
}
