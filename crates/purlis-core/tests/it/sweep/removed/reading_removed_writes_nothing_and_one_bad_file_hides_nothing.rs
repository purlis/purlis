// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Reading Removed writes nothing, and one bad file hides nothing** (R-153, R-154, R-161, from
//! the self-review of #8139): a chat's sandbox reads app state and never writes it, so reading
//! makes and changes nothing (a folder's mode stays as it is); a month file that cannot be opened
//! is counted and the others still read; an expiry goes on past a folder that is not a
//! workspace's; an append makes an existing month file private; and only a `v` above this
//! version's is another version's, while `"v":"1"` is a line that does not parse.

use std::os::unix::fs::PermissionsExt as _;

use purlis_core::sweep::removed::{self, Clocks};

use super::{WS, keep_for, line_at, month_file, store, time};

fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn reading_removed_writes_nothing_and_one_bad_file_hides_nothing() {
    purlis_core::unsteered!();
    let now = time("2026-11-30T00:00:00Z");
    let (_dir, removed) = store();
    let one = line_at("2026-11-29T09:00:00Z", 1);
    removed.append(WS, &one).unwrap();
    removed
        .append(WS, &line_at("2026-10-31T12:00:00Z", 2))
        .unwrap();

    // Reading changes no folder's mode, and makes nothing.
    let ws = removed.folder().join(WS);
    std::fs::set_permissions(&ws, std::fs::Permissions::from_mode(0o500)).unwrap();
    let read = removed.read(WS, now, keep_for()).unwrap();
    assert_eq!(read.entries.len(), 2);
    assert_eq!(mode(&ws), 0o500, "reading wrote the folder's mode");
    assert_eq!(removed.unreadable().unwrap(), 0);
    assert_eq!(mode(&ws), 0o500);
    let (_none, empty) = store();
    assert_eq!(
        empty.read(WS, now, keep_for()).unwrap(),
        removed::Read::default()
    );
    assert!(!empty.folder().exists(), "reading made the folder");
    std::fs::set_permissions(&ws, std::fs::Permissions::from_mode(0o700)).unwrap();

    // A month file that cannot be opened is counted; the others still read.
    let october = month_file(&removed, "2026-10");
    std::fs::set_permissions(&october, std::fs::Permissions::from_mode(0o000)).unwrap();
    let read = removed.read(WS, now, keep_for()).unwrap();
    assert_eq!(
        read.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [one.id]
    );
    assert_eq!(read.unreadable, 1);
    std::fs::set_permissions(&october, std::fs::Permissions::from_mode(0o600)).unwrap();

    // An append makes an existing month file private.
    std::fs::set_permissions(&october, std::fs::Permissions::from_mode(0o644)).unwrap();
    removed
        .append(WS, &line_at("2026-10-30T09:00:00Z", 3))
        .unwrap();
    assert_eq!(mode(&october), 0o600);

    // `"v":"1"` does not parse and is counted; `"v":2` is another version's.
    let november = month_file(&removed, "2026-11");
    let mut odd = serde_json::to_value(line_at("2026-11-29T10:00:00Z", 4)).unwrap();
    odd["v"] = "1".into();
    let text = std::fs::read_to_string(&november).unwrap();
    std::fs::write(
        &november,
        format!("{text}{odd}\n{{\"v\":2,\"later\":true}}\n"),
    )
    .unwrap();
    assert_eq!(removed.read(WS, now, keep_for()).unwrap().unreadable, 1);

    // An expiry goes on past a folder that is not a workspace's.
    std::fs::create_dir(removed.folder().join("a\\b")).unwrap();
    let gone = removed::expire(
        &removed,
        time("2026-12-15T00:00:00Z"),
        keep_for(),
        Clocks::Agree,
    )
    .unwrap();
    assert_eq!(gone, [october]);
    assert_eq!(
        removed.unreadable().unwrap(),
        1,
        "the odd line; a folder that is not a workspace's is passed by"
    );
}
