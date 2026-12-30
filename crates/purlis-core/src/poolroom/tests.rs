// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const GB: u64 = 1_000_000_000;

fn data(free: Option<u64>, holders: &[(HolderKind, u64)]) -> RefusalData {
    RefusalData {
        free,
        holders: holders
            .iter()
            .map(|(kind, bytes)| Holder {
                kind: *kind,
                bytes: *bytes,
            })
            .collect(),
        ..RefusalData::default()
    }
}

#[test]
fn it_says_how_much_is_free_and_what_holds_the_rest() {
    let two = [
        (HolderKind::BranchFolders, 310 * GB),
        (HolderKind::Caches, 12 * GB),
    ];
    assert_eq!(
        said("builds", &data(Some(2 * GB + GB / 2), &two)),
        "No room on builds: 2 GB free. Branch folders hold 310 GB, caches 12 GB."
    );
    let others = [
        (HolderKind::Profiles, 9 * GB),
        (HolderKind::Repositories, 340_000_000),
    ];
    assert_eq!(
        said("builds", &data(Some(40_000_000), &others)),
        "No room on builds: 40 MB free. Conversations and sign-ins hold 9 GB, repositories 340 MB."
    );
}

#[test]
fn a_send_larger_than_what_is_free_says_what_it_needs() {
    let of = |needs: u64, free: u64| {
        let data = RefusalData {
            needs: Some(needs),
            ..data(Some(free), &[(HolderKind::Caches, 12 * GB)])
        };
        said("builds", &data)
    };
    assert_eq!(
        of(40 * GB, 30 * GB),
        "No room on builds: 30 GB free, and the code needs 40 GB. Caches hold 12 GB."
    );
    assert_eq!(
        of(30 * GB + GB / 2, 30 * GB),
        "No room on builds: 30 GB free, and the code needs more. Caches hold 12 GB."
    );
    assert_eq!(
        of(9, 2 * GB),
        "No room on builds: 2 GB free. Caches hold 12 GB.",
        "the disk is below its floor, whatever the send needs"
    );
}

#[test]
fn an_older_runner_a_later_kind_and_a_size_of_nothing_leave_the_holders_out() {
    assert_eq!(
        said("builds", &data(Some(2 * GB), &[])),
        "No room on builds: 2 GB free."
    );
    let odd = [(HolderKind::Unknown, 90 * GB), (HolderKind::Caches, 0)];
    assert_eq!(
        said("builds", &data(Some(2 * GB), &odd)),
        "No room on builds: 2 GB free."
    );
    assert_eq!(
        said("builds", &data(None, &[])),
        "No room on builds: its runner's disk is full."
    );
}

#[test]
fn no_more_than_three_holders_are_said_whatever_a_runner_names() {
    let many = [(HolderKind::Caches, GB); 40];
    assert_eq!(
        said("builds", &data(Some(0), &many)),
        "No room on builds: less than 1 MB free. Caches hold 1 GB, caches 1 GB, caches 1 GB."
    );
}

#[test]
fn a_pool_is_said_once_whatever_the_number_of_tries_and_goes_once_it_had_room() {
    // This process's own, so its pools are named as no other test's.
    let of = |pool: &str| -> Vec<NoRoom> {
        let mut found = found_now();
        found.retain(|one| one.pool == pool);
        found
    };
    refused("room-one", &data(Some(2 * GB), &[]));
    refused("room-two", &data(Some(3 * GB), &[]));
    let first = of("room-one")[0].refusal;
    let said = refused("room-one", &data(Some(GB), &[]));

    let one = of("room-one");
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].said, said);
    assert_ne!(one[0].refusal, first, "one put away is said again");

    had_room("room-one");
    assert!(of("room-one").is_empty());
    assert_eq!(of("room-two").len(), 1);
    had_room("room-two");
}
