// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-197, J-2: the Explorer's Remove says why it could not remove** (design §3.9): with the
//! trash path on, a step 10 that an open handle refuses past its three retries leaves the folder
//! where it was, and the Explorer's error line reads "purlis could not remove it: {why}.", with
//! the failure's `short()` form. The retries wait on T1's clock, advanced here, never a sleep.

use purlis_core::dispatchplace::{self, ExplorerRemove, OpenChats};
use purlis_core::finished::Forge;
use purlis_core::sweep::Limits;
use purlis_core::worktree::git::Isolated;

use super::super::super::support::Fixture;
use super::super::manifest::plane_and_folder;
use super::{Bench, Scripted};

/// The Explorer's Remove of `piece`, never forced, through the bench's trash path, the
/// bench's clock advanced at each wait until it ends.
pub fn removed_from_the_explorer(f: &Fixture, piece: &str, bench: &Bench) -> Result<(), String> {
    let limits = Limits::default();
    let each = u64::try_from(
        (limits.rename_retry_over / u32::try_from(limits.rename_retries).unwrap()).as_millis(),
    )
    .unwrap();
    let path = bench.path();
    std::thread::scope(|scope| {
        let running = scope.spawn(|| {
            dispatchplace::remove_from_the_explorer_through(
                &f.plane,
                &f.ws,
                &f.repo,
                piece,
                false,
                || false,
                Forge::none(),
                &ExplorerRemove {
                    open: &OpenChats::nobody,
                    isolation: &Isolated::default(),
                    now: jiff::Timestamp::from_second(super::super::RUN_AT).unwrap(),
                    queue: None,
                },
                Some(&path),
            )
        });
        let mut advanced = 0;
        while !running.is_finished() {
            if bench.clock.waits_begun() > advanced {
                bench.clock.advance(each);
                advanced += 1;
            }
            std::thread::yield_now();
        }
        running.join().unwrap()
    })
}

#[test]
fn the_explorer_s_remove_says_why_it_could_not_remove() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default().busy(4));

    let said = removed_from_the_explorer(&f, "done", &bench);

    assert_eq!(
        said,
        Err("purlis could not remove it: something has files open in it.".to_owned())
    );
    assert_eq!(
        bench.rename.tried(),
        (4, 0),
        "tried, then three times again"
    );
    assert!(
        done.join("README.md").is_file(),
        "the folder is where it was"
    );
}
