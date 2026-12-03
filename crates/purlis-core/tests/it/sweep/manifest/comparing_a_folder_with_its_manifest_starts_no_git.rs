// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-100: after the judge, no git** (design §3.4, C8): M0 and a second walk of the same folder,
//! and their comparison, start no process, under the process spy that counts every start; and
//! the manifest's module names no way to start one.

use purlis_core::forklock::counting;
use purlis_core::sweep::manifest;

use super::{plane_and_folder, record_of};

#[test]
fn comparing_a_folder_with_its_manifest_starts_no_git() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    std::fs::create_dir_all(done.join("target/debug")).unwrap();
    std::fs::write(done.join("target/debug/app"), "built\n").unwrap();
    // `target/` is a build output beside the manifest of the build that writes it.
    std::fs::write(done.join("Cargo.toml"), "[package]\n").unwrap();
    let record = record_of(&f, "done");

    let ((m0, m1), tally) = counting::counted(|| {
        let m0 = manifest::take(&done, &record, vec!["target/".to_owned()], 64).expect("M0");
        let m1 = manifest::again(&done, &record, &m0).expect("M1");
        (m0, m1)
    });
    assert!(m1.same(&m0), "{m0:?}\n{m1:?}");
    assert_eq!(tally.started, 0, "{:?}", tally.programs);
    // The positive control: the same spy counts a git started in its scope.
    let ((), control) = counting::counted(|| {
        let _ = purlis_core::worktree::list(&f.plane, &f.ws, &f.repo);
    });
    assert!(control.started > 0, "the spy counts nothing: {control:?}");

    // And the module itself names no way to start a process.
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/sweep/manifest.rs"
    ))
    .unwrap();
    for named in ["Command", "process::", "git::", "forklock", "spawn"] {
        assert!(
            !source.contains(named),
            "the manifest's module names `{named}`"
        );
    }
}
