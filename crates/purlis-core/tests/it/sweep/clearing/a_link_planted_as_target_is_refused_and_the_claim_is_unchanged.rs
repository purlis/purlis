// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-240**: a link planted as `target` is refused and nothing outside the folder moves; and a
//! clearing of a real output leaves the folder, its claim, its piece log and every other file of
//! the project byte for byte as they were, with no open marker.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use purlis_core::sweep::clearing::NotCleared;
use purlis_core::sweep::{Ended, Records as _};

use super::{Ask, Bench, CHAT, before, turn};

/// Every file below `at` but git's `index`, which a `git status` refreshes, by path and bytes;
/// links not followed.
fn every_file(at: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut waiting = vec![at.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                waiting.push(entry.path());
            } else if kind.is_file() && entry.file_name() != "index" {
                files.insert(entry.path(), std::fs::read(entry.path()).unwrap());
            }
        }
    }
    files
}

#[test]
fn a_link_planted_as_target_is_refused_and_the_claim_is_unchanged() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["node_modules"]);
    let one = bench.at("one");
    let sibling = bench.plane.join("sibling");
    std::fs::create_dir(&sibling).unwrap();
    std::fs::write(sibling.join("theirs"), "theirs").unwrap();
    let target = one.join("target");
    std::os::unix::fs::symlink(&sibling, &target).unwrap();
    let modules = one.join("node_modules");
    let now = bench.since_changed(&modules, 120);
    let who = bench.claimed(before(now, 300));
    let mut was = every_file(&bench.plane);

    let cleared = bench.clear(
        &Ask {
            who,
            events: turn(CHAT, before(now, 300), before(now, 90)),
            ..Ask::default()
        },
        &[target.clone(), modules.clone()],
        now,
    );

    assert_eq!(
        cleared.entries,
        std::slice::from_ref(&modules),
        "{cleared:?}"
    );
    assert_eq!(cleared.refused, [(target.clone(), NotCleared::Link)]);
    assert!(target.symlink_metadata().unwrap().is_symlink());
    assert!(!bench.records.being_removed(&bench.folder("one")).unwrap());
    let handed = bench.handed();
    let [mark] = handed[..] else {
        panic!("one mark handed on: {handed:?}")
    };
    assert_eq!(bench.child(mark, now).ended, Some(Ended::Deleted(4)));
    was.retain(|path, _| !path.starts_with(&modules));
    assert_eq!(every_file(&bench.plane), was);
}
