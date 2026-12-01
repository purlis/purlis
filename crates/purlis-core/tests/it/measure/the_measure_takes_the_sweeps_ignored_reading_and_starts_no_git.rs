// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure takes the sweep's own `--ignored` reading and starts no git** (R-544's later
//! part, design §5.1, review3 I8; carried from D1, #8149): `sweep::run` hands each folder that
//! is there its `git status --ignored` reading in `Swept::ignored`, one `status` per folder,
//! whether `finished::own` read it (once: `ignored_kept` reads the same one) or the folder was
//! kept before it (git's lock here), and
//! `measure::outputs` names the build outputs from it with no process at all.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting;
use purlis_core::measure::worker::Shown;
use purlis_core::measure::{self, Kind};

use super::super::support::{self, git};
use super::super::sweep::{cut, proposed};
use super::{Recorded, folder, then_idle, worker};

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

    for (one, ignored) in &swept.ignored {
        let (path, outputs) = measure::outputs(&f.plane, one, ignored).expect("a folder");
        assert_eq!(outputs, vec![(path.join("target"), Kind::Target)]);
    }

    // The worker itself, handed the sweep's readings, with the real `du`, in a scope of its own.
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let du = Arc::new(Recorded::real());
    counting::counted(|| {
        let scope = counting::carried();
        let worker = worker(&f.plane, &clock, &du, &Shown::new(), scope.clone(), None);
        let before = scope.snapshot();
        then_idle(&clock, || worker.swept(&swept.ignored, &[]));
        let measuring = scope.snapshot().since(&before);

        assert_eq!(du.walked().len(), 2, "one walk per folder");
        let gits = measuring
            .programs
            .iter()
            .filter(|argv| {
                argv.split(' ')
                    .any(|part| part == "git" || part.ends_with("/git"))
            })
            .count();
        assert_eq!(
            gits, 0,
            "the measure starts no git: {:?}",
            measuring.programs
        );
        // Exactly one walk per folder: in the background class, or, where this machine refuses
        // the class (a sandbox denying `setpriority`), the refused wrapper and the same `du`
        // plain, one of each per folder.
        let count = |is: &dyn Fn(&str) -> bool| {
            measuring
                .programs
                .iter()
                .filter(|argv| is(argv.as_str()))
                .count()
        };
        let wrapped = count(&|argv| {
            argv.starts_with("/usr/sbin/taskpolicy -b du -kxP ")
                || argv.starts_with("ionice -t -c3 nice -n 19 du -kxP ")
        });
        let plain = count(&|argv| argv.starts_with("du -kxP "));
        assert_eq!(wrapped, 2, "{:?}", measuring.programs);
        assert!(plain == 0 || plain == wrapped, "{:?}", measuring.programs);
        assert_eq!(
            measuring.started,
            wrapped + plain,
            "nothing but du: {:?}",
            measuring.programs
        );
    });
}
