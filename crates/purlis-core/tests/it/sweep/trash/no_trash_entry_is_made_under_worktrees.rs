// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-136: no trash entry is made under `.worktrees`.** For any folder and any number of
//! `EXDEV` answers, no rename is asked into a place under a `.worktrees` folder, and nothing of
//! the mark's is left there. Already true when this was written, so it was shown red by making
//! `.worktrees/.trash` the first place.

use std::path::Path;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use purlis_core::sweep::trash::{self, Landed};

use super::{Exdev, WS, laid, mark};

/// Every path below `dir` whose name is `name`.
fn found(dir: &Path, name: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in read {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_name() == name {
            out.push(path.clone());
        }
        if entry.file_type().unwrap().is_dir() {
            out.extend(found(&path, name));
        }
    }
    out
}

#[test]
fn no_trash_entry_is_made_under_worktrees() {
    purlis_core::unsteered!();
    let mut runner = TestRunner::new(ProptestConfig {
        cases: 48,
        ..ProptestConfig::default()
    });
    let any = (
        "[a-z][a-z0-9-]{0,11}",
        "[a-z][a-z0-9-]{0,23}",
        0usize..4,
        1u64..1000,
    );
    runner
        .run(&any, |(repo, piece, exdev, n)| {
            let l = laid();
            let folder = l.folder(&repo, &piece);
            let id = mark(n);
            let rename = Exdev::times(exdev);
            let landed = trash::move_in(&l.places(), WS, &folder, id, &rename).unwrap();
            prop_assert_eq!(matches!(landed, Landed::OtherDisk), exdev >= 2);
            for asked in rename.asked() {
                prop_assert!(
                    !asked
                        .components()
                        .any(|part| part.as_os_str() == ".worktrees"),
                    "asked into {}",
                    asked.display()
                );
            }
            let worktrees = l.plane.join("workspaces").join(WS).join(".worktrees");
            prop_assert!(found(&worktrees, &id.to_string()).is_empty());
            prop_assert!(found(&worktrees, ".trash").is_empty());
            Ok(())
        })
        .unwrap();
}
