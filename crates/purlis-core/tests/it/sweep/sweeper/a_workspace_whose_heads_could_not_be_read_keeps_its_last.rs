// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A workspace whose repo heads could not be read keeps the heads its last round read**
//! (M1, R-299): a failed read of Changes never reads as "no repo has a head", and a workspace
//! no longer listed keeps none.

use std::collections::BTreeMap;

use purlis_core::reposmodel::{Checks, ForgeState, RepoHead};
use purlis_core::sweep::sweeper::{Heads, kept_heads};

fn a_head(ahead: u32) -> RepoHead {
    RepoHead {
        branch: "main".to_owned(),
        on_default: true,
        ahead,
        behind: 0,
        checks: Checks::Passing,
        uncommitted: 0,
        forge: ForgeState::NotAskedYet,
        facts: Vec::new(),
    }
}

#[test]
fn a_workspace_whose_heads_could_not_be_read_keeps_its_last() {
    purlis_core::unsteered!();
    let api = |ahead| BTreeMap::from([("api".to_owned(), a_head(ahead))]);
    let before: Heads = BTreeMap::from([
        ("alpha".to_owned(), api(1)),
        ("beta".to_owned(), api(2)),
        ("gone".to_owned(), api(3)),
    ]);
    let read = BTreeMap::from([
        ("alpha".to_owned(), Some(api(4))),
        ("beta".to_owned(), None),
        ("new".to_owned(), None),
    ]);

    let kept = kept_heads(&before, read);

    assert_eq!(
        kept,
        BTreeMap::from([("alpha".to_owned(), api(4)), ("beta".to_owned(), api(2))]),
        "alpha as read, beta as before, and neither a workspace no longer listed nor one never read"
    );
}
