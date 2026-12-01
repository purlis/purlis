// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure takes the sweep's own `--ignored` reading and starts no git** (R-544's later
//! part, design §5.1, review3 I8; carried from D1, #8149): `sweep::run` hands each folder that
//! is there its `git status --ignored` reading in `Swept::ignored`, one `status` per folder,
//! whether `finished::own` read it (once: `ignored_kept` reads the same one) or the folder was
//! kept before it (git's lock here), and
//! `measure::outputs` names the build outputs from it with no process at all.

use purlis_core::forklock::counting;
use purlis_core::measure::{self, Kind, WalkingMeasure};

use super::super::support::{self, git};
use super::super::sweep::{cut, proposed};
use super::folder;

#[test]
fn the_measure_takes_the_sweeps_ignored_reading_and_starts_no_git() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    std::fs::write(f.clone.join("Cargo.toml"), "[package]\n").unwrap();
    std::fs::write(f.clone.join(".gitignore"), "target/\n").unwrap();
    git(&f.clone, &["add", "."]);
    git(&f.clone, &["commit", "-q", "-m", "a crate"]);
    let done = cut(&f.plane, "alpha", "api", "done");
    let locked = cut(&f.plane, "alpha", "api", "locked");
    for at in [&done, &locked] {
        std::fs::create_dir_all(at.join("target/debug")).unwrap();
        std::fs::write(at.join("target/debug/app"), vec![7u8; 64 * 1024]).unwrap();
    }
    git(&f.clone, &["worktree", "lock", locked.to_str().unwrap()]);

    let (swept, sweeping) = counting::counted(|| proposed(&f.plane, &["alpha"]));

    assert!(
        swept.proposed.iter().any(|(one, _)| *one == folder("done")),
        "the positive control: done is finished: {swept:?}"
    );
    assert!(
        swept.kept.iter().any(|(one, _)| *one == folder("locked")),
        "locked is kept before its files are read: {swept:?}"
    );
    for piece in ["done", "locked"] {
        assert_eq!(
            swept.ignored.get(&folder(piece)),
            Some(&vec!["target/".to_owned()]),
            "{piece} carries its reading: {:?}",
            swept.ignored
        );
    }
    // The reading the measure takes, `status --porcelain --untracked-files=all
    // --ignored=matching`; the links' own `-z` reading (`finished::link_targets`) aside.
    let statuses = sweeping
        .programs
        .iter()
        .filter(|argv| {
            argv.ends_with(" status --porcelain --untracked-files=all --ignored=matching")
        })
        .count();
    assert_eq!(statuses, 2, "one ignored reading per folder, not one more");

    let fake = WalkingMeasure::default();
    let ((), measuring) = counting::counted(|| {
        for (one, ignored) in &swept.ignored {
            let (path, outputs) = measure::outputs(&f.plane, one, ignored).expect("a folder");
            assert_eq!(outputs, vec![(path.join("target"), Kind::Target)]);
            let measured = measure::folder(&fake, &path, &outputs);
            assert!(measured.build_outputs_kb().is_some_and(|kb| kb >= 64));
        }
    });
    assert_eq!(fake.calls(), 2, "one walk per folder");
    assert_eq!(
        measuring.started, 0,
        "the measure starts no git: {:?}",
        measuring.programs
    );
}
