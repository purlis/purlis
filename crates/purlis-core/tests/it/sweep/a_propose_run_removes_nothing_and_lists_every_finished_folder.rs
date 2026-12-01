// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A propose run removes nothing and lists every finished folder** (R-565, R-051's and
//! R-053's run-level halves): across two workspaces in one run, a folder on its base and one a
//! squash merge carried are proposed; one an open chat stands in is listed as finished and held
//! (D28.6, F1.1); one with uncommitted work is kept with its reason; every folder stays on disk
//! and in git's list, and nothing is written through `Records`.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::NotFinished;
use purlis_core::sweep::{Because, Counting, Folder, Kept, Mode, Removal, Scope};

use super::super::support::{self, git};
use super::{another_clone, cut, swept_with};

fn folder(ws: &str, repo: &str, piece: &str) -> Folder {
    Folder {
        ws: ws.to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    }
}

#[test]
fn a_propose_run_removes_nothing_and_lists_every_finished_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let site = another_clone(&f, "beta", "site");
    let on_base = cut(&f.plane, "alpha", "api", "on-base");
    let dirty = cut(&f.plane, "alpha", "api", "dirty");
    std::fs::write(dirty.join("README.md"), "changed\n").unwrap();
    let carried = cut(&f.plane, "beta", "site", "carried");
    std::fs::write(carried.join("NOTES.md"), "notes\n").unwrap();
    git(&carried, &["add", "NOTES.md"]);
    git(&carried, &["commit", "-q", "-m", "notes"]);
    git(&site, &["merge", "-q", "--squash", "carried"]);
    git(&site, &["commit", "-q", "-m", "squashed notes"]);
    let held = cut(&f.plane, "beta", "site", "held");
    let stand_at = std::fs::canonicalize(&held).unwrap();
    let open = move || OpenChats {
        stand_at: vec![stand_at.clone()],
        ..OpenChats::nobody()
    };

    let records = Counting::default();
    let (swept, _) = swept_with(
        &f.plane,
        Scope::Every {
            ws: vec!["alpha".to_owned(), "beta".to_owned()],
        },
        Mode::Propose,
        &records,
        &open,
    );

    for (at, clone) in [
        (&on_base, &f.clone),
        (&dirty, &f.clone),
        (&carried, &site),
        (&held, &site),
    ] {
        assert!(at.is_dir(), "{} is still on disk", at.display());
        let listed =
            String::from_utf8_lossy(&git(clone, &["worktree", "list"]).stdout).into_owned();
        assert!(
            listed.contains(at.file_name().unwrap().to_str().unwrap()),
            "{} is still in git's list:\n{listed}",
            at.display()
        );
    }
    let mut proposed = swept.proposed.clone();
    proposed.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        proposed,
        [
            (
                folder("alpha", "api", "on-base"),
                Removal::Proposed(Because::NotChosenYet)
            ),
            (
                folder("beta", "site", "carried"),
                Removal::Proposed(Because::NotChosenYet)
            ),
            (
                folder("beta", "site", "held"),
                Removal::Held {
                    by: "a chat".to_owned()
                }
            ),
        ]
    );
    let mut kept = swept.kept.clone();
    kept.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        kept,
        [
            (
                folder("alpha", "api", "dirty"),
                Kept::Not(NotFinished::Uncommitted(vec!["README.md".to_owned()]))
            ),
        ]
    );
    assert!(swept.removed.is_empty() && swept.failed.is_empty());
    let calls = records.calls();
    assert_eq!(
        (calls.step, calls.removed),
        (0, 0),
        "a propose run writes nothing through Records: {calls:?}"
    );
}
