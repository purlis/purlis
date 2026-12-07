// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **With no data home the sweep proposes, and Remove keeps the branch** (R-135, R-061): over
//! records that record nothing for want of a data home, Auto's run has only proposals, each with
//! that reason; the person's Remove takes today's path, keeps the branch, writes no line and
//! says it cannot be restored. A data home whose project state is not made yet is not "no data
//! home": the terminal's records make it, and the removal is recorded through the steps.

use purlis_core::pieces::Who;
use purlis_core::sweep::{Because, Judge, Mode, NotRecorded, Removal, Unrecorded};

use super::super::super::support::{self, git};
use super::super::{cut, every, swept};

fn has_branch(clone: &std::path::Path, branch: &str) -> bool {
    support::git_tried(
        clone,
        &["rev-parse", "--verify", &format!("refs/heads/{branch}")],
    )
    .status
    .success()
}

#[test]
fn with_no_data_home_the_sweep_proposes_and_remove_keeps_the_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let one = cut(&f.plane, "alpha", "api", "one");
    let two = cut(&f.plane, "alpha", "api", "two");
    let none = NotRecorded(Unrecorded::NoDataHome);

    let (answered, said) = swept(&f.plane, every(&["alpha"]), Mode::Auto, &none);
    assert!(answered.removed.is_empty(), "{said:?}");
    assert_eq!(answered.proposed.len(), 2);
    for (_, removal) in &answered.proposed {
        assert_eq!(removal, &Removal::Proposed(Because::NoDataFolder));
    }
    assert!(one.is_dir() && two.is_dir());

    let (answered, said) = swept(
        &f.plane,
        every(&["alpha"]),
        Mode::You {
            judge: Judge::Finished,
        },
        &none,
    );
    assert_eq!(answered.removed.len(), 2, "{said:?}\n{answered:?}");
    assert!(!one.exists() && !two.exists());
    assert!(
        has_branch(&f.clone, "one") && has_branch(&f.clone, "two"),
        "kept"
    );
    for piece in ["one", "two"] {
        let sentence = format!(
            "Removed api · {piece}. It cannot be restored: purlis has no data folder on this \
             machine. Its branch `{piece}` is kept."
        );
        assert!(said.contains(&sentence), "{sentence}\n{said:?}");
    }
    assert!(
        !said.iter().any(|l| l.contains("Deleted branch")),
        "{said:?}"
    );

    // prune over records that record nothing keeps every branch, its gone-folder pass too.
    let h = support::plane_with_clone("api");
    for piece in ["four", "five"] {
        cut(&h.plane, "alpha", "api", piece);
    }
    let mut said = Vec::new();
    let code = purlis_core::prune::prune(
        &purlis_core::prune::Asked {
            ws: "alpha",
            repo: None,
            dry_run: false,
            keep_branches: false,
            no_wait: false,
            forge: purlis_core::finished::Forge::none(),
            open: &purlis_core::dispatchplace::OpenChats::nobody,
            records: &none,
        },
        &purlis_core::prune::Asker {
            who: &Who::here(None, None, None),
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        &h.plane,
        "2026-11-29T09:00:00Z".parse().unwrap(),
        &mut |line| said.push(support::folders::spoken(&line)),
    );
    assert_eq!(code, 0, "{said:?}");
    assert!(
        has_branch(&h.clone, "four") && has_branch(&h.clone, "five"),
        "every branch kept: {said:?}"
    );
    assert!(
        !said.iter().any(|l| l.contains("Deleted branch")),
        "{said:?}"
    );

    // A data home with no state made yet for this project: made, and recorded.
    let g = support::plane_with_clone("api");
    let three = cut(&g.plane, "alpha", "api", "three");
    assert!(
        purlis_core::appstate::dir(&g.plane).is_none(),
        "not made yet"
    );
    let records = purlis_core::prune::records_for(
        &g.plane,
        false,
        false,
        "2026-11-29T09:00:00Z".parse().unwrap(),
    )
    .unwrap();
    assert!(records.unrecorded().is_none(), "recorded, not today's path");
    let mut said = Vec::new();
    let code = purlis_core::prune::prune(
        &purlis_core::prune::Asked {
            ws: "alpha",
            repo: None,
            dry_run: false,
            keep_branches: false,
            no_wait: false,
            forge: purlis_core::finished::Forge::none(),
            open: &purlis_core::dispatchplace::OpenChats::nobody,
            records: &*records,
        },
        &purlis_core::prune::Asker {
            who: &Who::here(None, None, None),
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        &g.plane,
        "2026-11-29T09:00:00Z".parse().unwrap(),
        &mut |line| said.push(support::folders::spoken(&line)),
    );
    assert_eq!(code, 0, "{said:?}");
    assert!(!three.exists());
    let state = purlis_core::appstate::dir(&g.plane).expect("made");
    let marks = std::fs::read_dir(state.join("removing"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".jsonl")
        })
        .count();
    assert_eq!(marks, 1, "one mark, recorded through the steps");
    let _ = git;
}
