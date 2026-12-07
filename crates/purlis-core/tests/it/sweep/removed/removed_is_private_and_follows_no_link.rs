// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Removed is this user's alone and follows no link** (R-153, design §3.6): its folders are
//! `0700` and its files `0600`; a month file that is a link is neither appended through nor read
//! through, nor expired through; a workspace folder that is a link is refused.

use std::os::unix::fs::MetadataExt as _;

use purlis_core::sweep::removed::{self, Clocks};

use super::{WS, keep_for, line_at, month_file, store, time};

#[test]
fn removed_is_private_and_follows_no_link() {
    purlis_core::unsteered!();
    let (dir, removed) = store();
    removed
        .append(WS, &line_at("2026-11-29T09:00:00Z", 1))
        .unwrap();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().mode() & 0o777;
    assert_eq!(mode(removed.folder()), 0o700);
    assert_eq!(mode(&removed.folder().join(WS)), 0o700);
    assert_eq!(mode(&month_file(&removed, "2026-11")), 0o600);

    // A month file that is a link, to a file outside.
    let outside = dir.path().join("outside.jsonl");
    let behind_the_link = line_at("2026-10-15T09:00:00Z", 2);
    let line = serde_json::to_string(&behind_the_link).unwrap();
    std::fs::write(&outside, format!("{line}\n")).unwrap();
    std::os::unix::fs::symlink(&outside, month_file(&removed, "2026-10")).unwrap();
    assert!(
        removed
            .append(WS, &line_at("2026-10-16T09:00:00Z", 3))
            .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(&outside).unwrap(),
        format!("{line}\n"),
        "not written through"
    );
    let read = removed
        .read(WS, time("2026-10-20T00:00:00Z"), keep_for())
        .unwrap();
    assert!(
        read.entries.iter().all(|e| e.id != behind_the_link.id),
        "not read through: {:?}",
        read.entries
    );
    assert_eq!(read.unreadable, 0);
    assert!(!removed.newer_version().unwrap());
    removed::expire(
        &removed,
        time("2027-01-01T00:00:00Z"),
        keep_for(),
        Clocks::Agree,
    )
    .unwrap();
    assert!(outside.exists(), "not expired through");

    // A workspace folder that is a link.
    let away = dir.path().join("away");
    std::fs::create_dir(&away).unwrap();
    std::os::unix::fs::symlink(&away, removed.folder().join("linked")).unwrap();
    assert!(
        removed
            .append("linked", &line_at("2026-11-29T09:00:00Z", 4))
            .is_err()
    );
    assert!(
        removed
            .read("linked", time("2026-11-30T00:00:00Z"), keep_for())
            .is_err()
    );
    assert_eq!(std::fs::read_dir(&away).unwrap().count(), 0);
    // A workspace's name is one plain name.
    for bad in ["", ".", "..", "a/b"] {
        assert!(
            removed
                .append(bad, &line_at("2026-11-29T09:00:00Z", 5))
                .is_err(),
            "{bad:?}"
        );
    }
}
