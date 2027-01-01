// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **On a person's computer caches go last** (D-DISK-12, #10751): once a run cleared the build
//! outputs that may go, and only where the disk is still low then.

use std::path::{Path, PathBuf};
use std::time::Duration;

use purlis_core::sweep::caches::home_in;
use purlis_core::sweep::removed::Clocks;

use super::Bench;
use super::a_run_clears_what_it_read::{GB, LOW, Pass, ROOM, reads};

/// The caches of a project no chat was started in for 31 days before `now`, and the project.
fn idle(bench: &Bench, now: jiff::Timestamp) -> (PathBuf, PathBuf) {
    let project = bench.data.parent().unwrap().join("idle");
    std::fs::create_dir_all(&project).unwrap();
    let home = home_in(&bench.data, &project);
    std::fs::create_dir_all(home.join("npm")).unwrap();
    let note = home.join(".purlis-project");
    std::fs::write(&note, project.display().to_string()).unwrap();
    let days = Duration::from_secs(31 * 24 * 60 * 60);
    std::fs::File::options()
        .write(true)
        .open(note)
        .unwrap()
        .set_modified(now.checked_sub(days).unwrap().into())
        .unwrap();
    (project, home)
}

/// A pass with every folder on one 1 TB disk, `free` GB of it free.
fn pass(bench: &Bench, free: u64) -> Pass {
    Pass {
        disks: vec![(Path::new("/").to_owned(), free * GB, 1_000 * GB)],
        ..Pass::of(bench, free)
    }
}

/// Low is under 100 GB, and there is room again one step past it.
#[test]
fn an_idle_projects_caches_go_only_where_the_build_outputs_were_not_enough() {
    purlis_core::unsteered!();
    for (free, target, goes) in [(LOW, 100, false), (LOW, 1, true), (ROOM, 1, false)] {
        let bench = Bench::built(&["target"]);
        let now = bench.later();
        let (project, home) = idle(&bench, now);
        let pass = Pass {
            sizes: bench.sizes("one", &[("target", target * GB)]),
            ..pass(&bench, free)
        };

        pass.run(&bench, &reads(&bench), now);

        let case = format!("{free} GB free, a target of {target}");
        assert_eq!(
            !bench.at("one").join("target").exists(),
            free == LOW,
            "{case}"
        );
        assert_eq!(!home.exists(), goes, "{case}");
        let went = pass.caches_went.into_inner();
        assert_eq!(went, if goes { vec![project] } else { vec![] }, "{case}");
    }
}

#[test]
fn no_caches_go_after_a_run_of_some_folders_or_while_the_clocks_disagree() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["node_modules"]);
    let now = bench.later();
    let (_, home) = idle(&bench, now);
    let read = reads(&bench);

    let some = Pass {
        whole: false,
        ..pass(&bench, LOW)
    };
    some.run(&bench, &read, now);
    assert!(home.exists(), "build outputs it did not read may be left");

    let moved = Pass {
        clocks: Clocks::Disagree,
        ..pass(&bench, LOW)
    };
    moved.run(&bench, &read, now);
    assert!(home.exists(), "how long it was idle is not known");

    pass(&bench, LOW).run(&bench, &read, now);
    assert!(!home.exists());
}
