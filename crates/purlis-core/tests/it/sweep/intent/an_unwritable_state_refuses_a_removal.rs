// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An unwritable state refuses a removal** (B-11): where the records read but cannot be
//! written (the reserve's place is taken by a folder), the person's Remove and a terminal prune answer
//! `StateUnwritable`, saying "purlis could not write its own records: {why}."; the folder, its
//! branch and git's registration are in place, and no `git worktree remove` started. It never
//! falls to the unrecorded path. And a project whose app state cannot be made refuses the
//! terminal's records before anything is tried.

use purlis_core::pieces::Who;
use purlis_core::sweep::{Because, Judge, Mode, Removal};

use super::super::super::support::{self, git};
use super::super::{cut, every, swept};
use super::state;

fn listed(clone: &std::path::Path, piece: &str) -> bool {
    String::from_utf8_lossy(&git(clone, &["worktree", "list"]).stdout).contains(piece)
}

fn has_branch(clone: &std::path::Path, branch: &str) -> bool {
    support::git_tried(
        clone,
        &["rev-parse", "--verify", &format!("refs/heads/{branch}")],
    )
    .status
    .success()
}

#[test]
fn an_unwritable_state_refuses_a_removal() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let folder = cut(&f.plane, "alpha", "api", "one");
    // The intent record reads, and no mark can be written: the reserve's place is a folder.
    let (s, _) = state();
    std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700)
        .create(s.state.join("reserve"))
        .unwrap();

    // The person's Remove.
    let (answered, said) = swept(
        &f.plane,
        every(&["alpha"]),
        Mode::You {
            judge: Judge::Finished,
        },
        &s.records,
    );
    assert!(answered.removed.is_empty() && answered.failed.is_empty());
    let [(_, Removal::Proposed(Because::StateUnwritable(why)))] = answered.proposed.as_slice()
    else {
        panic!("{answered:?}")
    };
    let words = purlis_core::sweep::said::state_unwritable(why);
    assert!(words.starts_with("purlis could not write its own records: "));
    assert!(said.iter().any(|line| line.contains(&words)), "{said:?}");
    assert!(folder.is_dir() && listed(&f.clone, "one") && has_branch(&f.clone, "one"));

    // A terminal prune, over the same records.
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
            records: &s.records,
        },
        &purlis_core::prune::Asker {
            who: &Who::here(None, None, None),
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        &f.plane,
        "2026-11-29T09:00:00Z".parse().unwrap(),
        &mut |line| said.push(support::folders::spoken(&line)),
    );
    assert_eq!(code, 1, "{said:?}");
    assert!(
        said.iter()
            .any(|l| l.contains("purlis could not write its own records: ")),
        "{said:?}"
    );
    assert!(folder.is_dir() && listed(&f.clone, "one") && has_branch(&f.clone, "one"));

    // A project whose app state cannot be made: refused, never the unrecorded path.
    let g = support::plane_with_clone("api");
    let fenced = purlis_core::names::state(&g.plane).join(purlis_core::appstate::FENCED_DATA);
    std::fs::create_dir_all(fenced.parent().unwrap()).unwrap();
    std::fs::write(&fenced, "not a folder").unwrap();
    assert!(purlis_core::appstate::kept_here(&g.plane));
    assert!(
        purlis_core::prune::records_for(
            &g.plane,
            false,
            false,
            "2026-11-29T09:00:00Z".parse().unwrap()
        )
        .is_err()
    );
}
