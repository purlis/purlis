// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An older purlis tidies beside the new records** (A2.4, R-076; design §3.2). An older
//! purlis holding the same project knows neither the claims lock's marks nor the intent
//! record. It keeps today's guarded tidy ([`dispatchplace::tidy`], which this build still
//! carries, and which reads nothing under `<state>/removing/` but a folder's open marker), and
//! it writes no Removed line.
//!
//! The new records are the ones this build writes, through its own writer: a removal that
//! ended, a mark in flight with its open marker and its lock held, a torn mark file and a
//! newer version's mark. The tidy is run over the same folders on two planes, one holding
//! those records and one holding none. On both it removes only the guarded finished folders
//! and keeps the rest for what they hold, so nothing errors. The records are left byte for byte
//! as they were, and no Removed line is added.
//!
//! One difference is this build's own: since A2.3 its tidy keeps a folder another removal's
//! open marker holds (R-131), so beside the records it keeps `marked`. An older purlis, which
//! reads no marker, removes it as the tidy does on the plane without the records.

use purlis_core::dispatchplace::{self, OpenChats, Tidied, Tree};
use purlis_core::finished::Forges;
use purlis_core::sweep::Mark;
use purlis_core::worktree::git::Isolated;

use super::super::super::support::{self, Fixture};
use super::super::swept_with;
use super::the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch::removed_lines;
use super::{cut, folder, marked_by_another, you};

/// The folder `piece` of `f`, as a tidy names it: on the branch it was cut on.
fn tree(f: &Fixture, piece: &str) -> Tree {
    Tree {
        workspace: f.ws.clone(),
        repo: f.repo.clone(),
        piece: piece.to_owned(),
        branch: Some(piece.to_owned()),
        there_before: false,
    }
}

/// Every file under `dir` and its bytes, sorted by path.
fn bytes_under(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                found.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    found.sort();
    found
}

/// What the older tidy does to `merged`, `dirty` and `marked` on a plane holding the new
/// records or none.
fn older_tidy(with_records: bool) -> Vec<(String, Tidied, bool)> {
    let f = support::plane_with_clone("api");
    // Merged into main and clean: the one the tidy takes.
    let merged = cut(&f, "merged");
    f.commit(&merged, "landed");
    support::git(&f.clone, &["merge", "-q", "--ff-only", "merged"]);
    // An uncommitted change: kept for it.
    let dirty = cut(&f, "dirty");
    std::fs::write(dirty.join("README.md"), "changed\n").unwrap();
    // Nothing committed: finished.
    cut(&f, "marked");
    let now = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let records = purlis_core::prune::records_for(&f.plane, false, false, now).unwrap();
    // The mark this build holds while the older tidy runs: in flight, its marker standing.
    let mut held = None;
    if with_records {
        // A removal this build finished: its mark ended, its Removed line written.
        cut(&f, "gone");
        let scope = purlis_core::sweep::Scope::Folders(vec![folder(&f, "gone")]);
        let (swept, said) = swept_with(&f.plane, scope, you(), &*records, &OpenChats::nobody);
        assert_eq!(swept.removed.len(), 1, "{said:?}");
        let mark = Mark {
            id: purlis_core::sweep::mark_id_at(now).unwrap(),
            folder: folder(&f, "marked"),
        };
        held = Some(records.lock_mark(&mark).unwrap().expect("its lock"));
        records.step(&mark, marked_by_another(&mark)).unwrap();
        let state = purlis_core::appstate::dir(&f.plane).expect("the state");
        assert!(purlis_core::sweep::intent::being_removed(&state, &mark.folder).unwrap());
        let removing = state.join("removing");
        // A torn mark file, and a newer version's.
        std::fs::write(
            removing.join(format!("{}.jsonl", ulid::Ulid::from_parts(1, 1))),
            "{\"v\":1,\"mark\":\"01J",
        )
        .unwrap();
        std::fs::write(
            removing.join(format!("{}.jsonl", ulid::Ulid::from_parts(2, 2))),
            "{\"v\":2,\"step\":\"what comes later\"}\n",
        )
        .unwrap();
    }
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    let before = bytes_under(&state.join("removing"));
    let lines_before = removed_lines(&f);

    let tidied: Vec<(String, Tidied, bool)> = ["merged", "dirty", "marked"]
        .into_iter()
        .map(|piece| {
            let went = dispatchplace::tidy(
                &f.plane,
                &tree(&f, piece),
                &Isolated::default(),
                Forges::none(),
            );
            let there = f
                .workspace()
                .join(".worktrees")
                .join(&f.repo)
                .join(piece)
                .exists();
            (piece.to_owned(), went, there)
        })
        .collect();

    assert_eq!(
        bytes_under(&state.join("removing")),
        before,
        "the older tidy left the new records as they were"
    );
    assert_eq!(removed_lines(&f), lines_before, "and wrote no Removed line");
    assert_eq!(
        std::fs::read_to_string(dirty.join("README.md")).unwrap(),
        "changed\n"
    );
    drop(held);
    tidied
}

#[test]
fn an_older_purlis_tidies_beside_the_new_records() {
    purlis_core::unsteered!();
    let want = |marked: (Tidied, bool)| {
        vec![
            ("merged".to_owned(), Tidied::Removed, false),
            ("dirty".to_owned(), Tidied::Kept, true),
            ("marked".to_owned(), marked.0, marked.1),
        ]
    };
    assert_eq!(
        older_tidy(false),
        want((Tidied::Removed, false)),
        "without the new records"
    );
    assert_eq!(
        older_tidy(true),
        want((Tidied::Kept, true)),
        "beside the new records, the folder another removal holds kept (A2.3)"
    );
}
