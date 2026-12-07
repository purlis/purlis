// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The small files beside Removed** (R-161): a truncated `clock.json`, `folders-seen.json`,
//! `sweep-consent.json` and `deleting-priority.json` each read empty, and so do one not there and
//! a link; each write goes to a temp file renamed over the file (the rename spy: the file is a
//! new inode, whole, private, and nothing is left beside it).

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt as _;

use purlis_core::sweep::small::{self, Small};

type Map = BTreeMap<String, u64>;

#[test]
fn the_small_state_files_read_unreadable_as_empty_and_write_by_rename() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let state = std::fs::canonicalize(dir.path()).unwrap().join("state");
    let names: Vec<&str> = Small::ALL.iter().map(|s| s.name()).collect();
    assert_eq!(
        names,
        [
            "folders-seen.json",
            "sweep-consent.json",
            "clock.json",
            "deleting-priority.json"
        ]
    );
    for which in Small::ALL {
        assert_eq!(small::read::<Map>(&state, which), Map::new(), "not there");
        let full = Map::from([("a".to_owned(), 1), ("b".to_owned(), 2)]);
        small::write(&state, which, &full).unwrap();
        let path = state.join(which.name());
        assert_eq!(small::read::<Map>(&state, which), full);
        assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);

        let text = std::fs::read(&path).unwrap();
        std::fs::write(&path, &text[..text.len() / 2]).unwrap();
        assert_eq!(
            small::read::<Map>(&state, which),
            Map::new(),
            "{} truncated",
            which.name()
        );

        let was = std::fs::metadata(&path).unwrap().ino();
        small::write(&state, which, &full).unwrap();
        assert_ne!(
            std::fs::metadata(&path).unwrap().ino(),
            was,
            "renamed into place, not written in it"
        );
        assert_eq!(small::read::<Map>(&state, which), full);

        std::fs::remove_file(&path).unwrap();
        let elsewhere = state.join("elsewhere.json");
        std::fs::write(&elsewhere, serde_json::to_vec(&full).unwrap()).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        assert_eq!(
            small::read::<Map>(&state, which),
            Map::new(),
            "a link is not followed"
        );
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(&elsewhere).unwrap();
    }
    let left: Vec<_> = std::fs::read_dir(&state)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "no temp file is left: {left:?}");
}
