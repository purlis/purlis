// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The choice of where a clone's history comes from (D4, D4.0).

use std::path::Path;

use purlis_session_protocol::session::{ForgeRole, ForgeWant};

use super::*;

const EVERY: Asked = Asked {
    source: CodeSource::Auto,
    link_leaves_this_machine: true,
    runner_fetches: true,
    from_forge: true,
};

/// R-116, R-117 (#9364): every condition holds, or the one that does not keeps the code on the
/// link alone; a workspace that allows the forge turns nothing on where the pool says `link`.
#[test]
fn each_condition_alone_turns_the_forge_off() {
    assert_eq!(may(EVERY), Ok(()));
    let cases = [
        (
            Asked {
                source: CodeSource::Link,
                ..EVERY
            },
            OverLink::PoolSaysLink,
        ),
        (
            Asked {
                link_leaves_this_machine: false,
                ..EVERY
            },
            OverLink::PoolOnThisMachine,
        ),
        (
            Asked {
                runner_fetches: false,
                ..EVERY
            },
            OverLink::RunnerCannotFetch,
        ),
        (
            Asked {
                from_forge: false,
                ..EVERY
            },
            OverLink::WorkspaceAsks,
        ),
    ];
    for (asked, why) in cases {
        assert_eq!(may(asked), Err(why));
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

/// A commit of `bytes` that do not compress, different for each `seed`.
fn commit(dir: &Path, file: &str, seed: u64, bytes: usize) -> String {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let noise: Vec<u8> = (0..bytes)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect();
    std::fs::write(dir.join(file), noise).unwrap();
    git(dir, &["add", file]);
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            file,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

/// R-115 (#9364, D4.0): an empty runner takes history from the forge, one that holds the base
/// keeps to the link, and so does a send whose forge download is far over its link size or over
/// Largest code sent.
#[test]
fn the_forge_is_used_only_where_it_carries_less_than_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().canonicalize().unwrap();
    git(&at, &["init", "-q", "-b", "main", "."]);
    let base = commit(&at, "history", 1, 3 * MIB as usize);
    let tip = commit(&at, "change", 2, 1024);
    let wants = [ForgeWant {
        role: ForgeRole::Default,
        oid: tip.clone(),
    }];
    let bounds = ForgeBounds {
        floor_mib: 1,
        margin: 1.5,
    };
    let weighed = |have: &[String], wants: &[ForgeWant], most| {
        weigh(&at, "main", have, wants, bounds, most).unwrap()
    };
    let most = 100 * MIB;

    assert_eq!(weighed(&[], &wants, most), Ok(Vec::new()));
    // A head the desktop does not hold leaves nothing out.
    assert_eq!(weighed(&["ab".repeat(20)], &wants, most), Ok(Vec::new()));
    assert_eq!(
        weighed(std::slice::from_ref(&base), &wants, most),
        Err(OverLink::RunnerHoldsMost)
    );
    assert_eq!(weighed(&[], &wants, MIB), Err(OverLink::OverSize));
    assert_eq!(weighed(&[], &[], most), Err(OverLink::NothingProven));

    // A branch of its own over the floor, and a default branch far past it in size.
    git(&at, &["checkout", "-q", "-b", "big", &base]);
    let far = commit(&at, "far", 3, 12 * MIB as usize);
    let wants = [ForgeWant {
        role: ForgeRole::Default,
        oid: far,
    }];
    assert_eq!(weighed(&[], &wants, most), Err(OverLink::ForgeBringsMore));
}

/// #9364: a runner's head that is no full commit id, such as `HEAD` or a ref name, is never
/// taken for a commit the runner holds, though the desktop's clone resolves it.
#[test]
fn a_runners_head_that_is_no_commit_id_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().canonicalize().unwrap();
    git(&at, &["init", "-q", "-b", "main", "."]);
    commit(&at, "history", 1, 3 * MIB as usize);
    let tip = commit(&at, "change", 2, 1024);
    let wants = [ForgeWant {
        role: ForgeRole::Default,
        oid: tip.clone(),
    }];
    let bounds = ForgeBounds {
        floor_mib: 1,
        margin: 1.5,
    };
    for named in ["HEAD", "main", "refs/heads/main", &tip[..12]] {
        assert_eq!(
            weigh(&at, "main", &[named.to_owned()], &wants, bounds, 100 * MIB).unwrap(),
            Ok(Vec::new()),
            "{named}"
        );
    }
}
