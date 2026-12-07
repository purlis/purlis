// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis worktree prune --dry-run` prints each folder's size from the cache** (R-157's
//! later part, design §5.3): over a kept `sizes.json`, the line of each proposed and each kept
//! folder carries its kept size, and a folder the cache has no figure for says none; nothing is
//! measured (prune holds no `Measure` at all). With no cache its words are as they were
//! (`prune_dry_run_prints_from_swept`, R-565).

use purlis_core::measure::sizes::{FolderSizes, Sizes};
use purlis_core::pieces::Who;
use purlis_core::prune::{self, Asked, Asker};

use super::super::support;
use super::super::sweep::cut;
use super::folder;

#[test]
fn prune_dry_run_prints_each_folders_size_from_the_cache() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    cut(&f.plane, "alpha", "api", "done");
    let ahead = cut(&f.plane, "alpha", "api", "ahead");
    f.commit(&ahead, "only-here");
    cut(&f.plane, "alpha", "api", "unmeasured");
    let data = purlis_core::appstate::data_home(&f.plane).expect("a data home");
    let mut kept = Sizes::load(&data, &f.plane);
    for (piece, total) in [("done", 2_147_483_648), ("ahead", 1_610_612_736)] {
        kept.set(
            folder(piece),
            FolderSizes {
                total: Some(total),
                build_outputs: Some(0),
                measured_at: 1_764_000_000_000,
                dirty: false,
            },
        );
    }
    kept.save().unwrap();

    let who = Who::here(None, None, None);
    let mut said = Vec::new();
    prune::prune(
        &Asked {
            ws: "alpha",
            repo: None,
            dry_run: true,
            keep_branches: true,
            no_wait: false,
            forge: purlis_core::finished::Forge::none(),
            open: &purlis_core::dispatchplace::OpenChats::nobody,
            records: &purlis_core::sweep::Memory::new().unwrap(),
        },
        &Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        &f.plane,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |line| said.push(line.to_string().trim_start_matches("• ").to_owned()),
    );

    let line = |start: &str| {
        said.iter()
            .find(|line| line.starts_with(start))
            .unwrap_or_else(|| panic!("no line {start}: {said:#?}"))
            .clone()
    };
    assert_eq!(
        line("Would remove api · done"),
        "Would remove api · done (2.0 GB)"
    );
    assert!(
        line("Kept api · ahead").starts_with("Kept api · ahead (1.5 GB): "),
        "{said:#?}"
    );
    assert_eq!(
        line("Would remove api · unmeasured"),
        "Would remove api · unmeasured",
        "no figure kept, none said"
    );
}
