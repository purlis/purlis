// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A store of a newer purlis closes automatic removal** (R-105, the `v` rule): a Removed
//! file or an intent record with a `"v"` this build does not know makes the version check
//! answer `Because::NewerVersion`, and every finished folder is proposed with it; with only
//! `"v":1` lines the check passes, and proposals carry `Because::NotChosenYet`.

use std::path::PathBuf;

use purlis_core::sweep::{self, Because, Mark, Mode, Records, Removal, RemovedLine, Scope, Step};

use super::super::support;
use super::{cut, swept};

/// A `Records` over two store folders, Removed's and the intent record's, that reads their
/// version and writes nothing.
struct Stores {
    removed: PathBuf,
    removing: PathBuf,
}

impl Records for Stores {
    fn step(&self, _: &Mark, _: Step) -> std::io::Result<()> {
        Ok(())
    }
    fn removed(&self, _: &RemovedLine) -> std::io::Result<()> {
        Ok(())
    }
    fn open_marks(&self, _: &str) -> std::io::Result<Vec<Mark>> {
        Ok(Vec::new())
    }
    fn lock_mark(&self, _: &Mark) -> std::io::Result<Option<purlis_core::filelock::Held>> {
        Ok(None)
    }
    fn newer_version(&self) -> std::io::Result<bool> {
        sweep::newer_version_in(&[&self.removed, &self.removing])
    }
    fn unreadable_marks(&self, _: &str) -> std::io::Result<Vec<sweep::UnreadableMark>> {
        Ok(Vec::new())
    }
    fn unrecorded(&self) -> Option<sweep::Unrecorded> {
        None
    }
    fn being_removed(&self, _: &sweep::Folder) -> std::io::Result<bool> {
        Ok(false)
    }
    fn steps_of(&self, _: ulid::Ulid) -> std::io::Result<Option<Vec<Step>>> {
        Ok(None)
    }
    fn has_removed(&self, _: &Mark) -> std::io::Result<bool> {
        Ok(false)
    }
    fn settle_marker(&self, _: &Mark) -> std::io::Result<()> {
        Ok(())
    }
    fn branch_for(
        &self,
        _: &Mark,
        _: sweep::BranchFate,
        _: jiff::Timestamp,
    ) -> std::io::Result<()> {
        Ok(())
    }
    fn restoring(&self, _: &Mark) -> std::io::Result<bool> {
        Ok(false)
    }
    fn forget_manifest(&self, _: &Mark) -> std::io::Result<()> {
        Ok(())
    }

    fn kept_manifest(&self, _: &Mark, _: &str) -> std::io::Result<Vec<u8>> {
        Err(std::io::Error::other("no manifest is kept here"))
    }

    fn keep_manifest(&self, _: &Mark, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
}

fn because_of_each(v_removed: u32, v_removing: u32) -> Vec<Removal> {
    let f = support::plane_with_clone("api");
    cut(&f.plane, "alpha", "api", "one");
    cut(&f.plane, "alpha", "api", "two");
    let state = tempfile::tempdir().unwrap();
    let removed = state.path().join("removed-folders/alpha");
    let removing = state.path().join("removing");
    std::fs::create_dir_all(&removed).unwrap();
    std::fs::create_dir_all(&removing).unwrap();
    std::fs::write(
        removed.join("2026-11.jsonl"),
        format!("{{\"v\":1,\"id\":\"a\"}}\n{{\"v\":{v_removed},\"id\":\"b\"}}\n"),
    )
    .unwrap();
    std::fs::write(
        removing.join("01JDQ.jsonl"),
        format!("{{\"v\":{v_removing},\"mark\":\"01JDQ\",\"step\":\"marked\"}}\n"),
    )
    .unwrap();
    let stores = Stores { removed, removing };
    let (answer, _) = swept(
        &f.plane,
        Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        Mode::Propose,
        &stores,
    );
    assert_eq!(answer.proposed.len(), 2, "{:?}", answer.kept);
    answer.proposed.into_iter().map(|(_, how)| how).collect()
}

#[test]
fn a_newer_v_closes_automatic_removal_and_proposes_with_newer_version() {
    purlis_core::unsteered!();
    let newer = Removal::Proposed(Because::NewerVersion);
    assert_eq!(
        because_of_each(2, 1),
        [newer.clone(), newer.clone()],
        "a newer Removed"
    );
    assert_eq!(
        because_of_each(1, 2),
        [newer.clone(), newer],
        "a newer intent record"
    );
    let not_yet = Removal::Proposed(Because::NotChosenYet);
    assert_eq!(because_of_each(1, 1), [not_yet.clone(), not_yet]);
    // UI.8's sentence, word for word (spec.md's Window copy row V1.2 owns).
    assert_eq!(
        sweep::said::NEWER_VERSION,
        "A newer purlis is managing this project's folders. Update purlis to remove folders \
         here again."
    );
}

/// **A newer store version reads the newer-purlis sentence** (F2.1, R-105, R-435): a `"v":2`
/// line removes nothing, proposes each finished folder with `Because::NewerVersion`, and the
/// reason the window shows for it is UI.8's sentence, word for word.
#[test]
fn a_newer_store_version_reads_the_newer_purlis_sentence() {
    use purlis_core::reposmodel::{Facts, Now, Reading, Reason, reasons};
    purlis_core::unsteered!();
    let now = Now::here(jiff::Timestamp::from_second(super::RUN_AT).unwrap());
    let said: Vec<Vec<String>> = because_of_each(2, 1)
        .into_iter()
        .map(|removal| {
            let facts = Facts {
                reading: Some(Reading {
                    finished: Some(removal),
                    kept: Vec::new(),
                }),
                ..Facts::default()
            };
            reasons::said(&facts, &sweep::Limits::default(), &now)
                .iter()
                .map(Reason::sentence)
                .collect()
        })
        .collect();
    let sentence = "A newer purlis is managing this project's folders. Update purlis to remove \
                    folders here again.";
    assert_eq!(said, [[sentence], [sentence]]);
}
