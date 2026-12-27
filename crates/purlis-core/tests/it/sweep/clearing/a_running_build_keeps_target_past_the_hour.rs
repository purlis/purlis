// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A build in progress is in use, whatever the clock says** (#8206's added criterion,
//! `docs/disk.md`): a folder whose last turn ended 90 minutes ago keeps its `target/` while a
//! build runs there, with a build slot and without one, and loses it once the build has ended
//! and the hour has passed.

use std::os::unix::fs::PermissionsExt as _;

use purlis_core::sweep::clearing::{InUse, NotCleared};

use super::{Ask, Bench, CHAT, before, standing, turn};

#[test]
fn a_running_build_keeps_target_past_the_hour() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    let one = bench.at("one");
    let target = one.join("target");
    // Where Cargo keeps its locks: a profile's folder, one below a triple's, the root, and a
    // triple's profile in a tool's own build folder.
    std::fs::create_dir_all(target.join("aarch64-apple-darwin/release")).unwrap();
    std::fs::create_dir_all(target.join("tool/aarch64-apple-darwin/debug")).unwrap();
    let locks = [
        "debug/.cargo-lock",
        "debug/.cargo-build-lock",
        "aarch64-apple-darwin/release/.cargo-lock",
        ".cargo-artifact-lock",
        "tool/aarch64-apple-darwin/debug/.cargo-lock",
    ]
    .map(|below| target.join(below));
    for lock in &locks {
        std::fs::write(lock, "").unwrap();
    }
    let now = bench.later();
    let clear = |builds: bool| {
        bench.clear(
            &Ask {
                who: standing(&one, builds),
                events: turn(CHAT, before(now, 200), before(now, 90)),
                ..Ask::default()
            },
            std::slice::from_ref(&target),
            now,
        )
    };
    let building = [(target.clone(), NotCleared::InUse(InUse::Building))];

    // With a slot.
    assert_eq!(clear(true).refused, building);
    // Without one: Cargo's own lock, wherever it keeps it.
    for lock in &locks {
        let held = std::fs::File::open(lock).unwrap();
        held.lock().unwrap();
        assert_eq!(clear(false).refused, building, "{}", lock.display());
    }
    // A lock that cannot be read counts as held. Root reads every file, so only elsewhere.
    let mode = |mode| std::fs::set_permissions(&locks[2], std::fs::Permissions::from_mode(mode));
    mode(0o000).unwrap();
    let unreadable = std::fs::File::open(&locks[2]).is_err();
    let answer = unreadable.then(|| clear(false));
    mode(0o644).unwrap();
    if let Some(answer) = answer {
        assert_eq!(answer.refused, building, "an unreadable lock");
    }
    assert!(target.join("made.txt").is_file());

    // The build ended.
    let cleared = clear(false);
    assert_eq!(cleared.entries, [target], "{cleared:?}");
}
