// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::PathBuf;

use purlis_core::measure::{Measure, Volume, WalkingMeasure};

use super::{Du, FreeSpace};

fn sized(at: &std::path::Path, bytes: usize) {
    std::fs::write(at, vec![3u8; bytes]).unwrap();
}

#[cfg(unix)]
#[test]
fn the_real_and_fake_measure_agree_on_a_temp_tree() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap().join("lane");
    for sub in [
        "app/src-tauri/target/debug/deps",
        "node_modules/a/b",
        "src",
        ".claude/.cc-writes",
    ] {
        std::fs::create_dir_all(folder.join(sub)).unwrap();
    }
    sized(
        &folder.join("app/src-tauri/target/debug/deps/libx.rlib"),
        300 * 1024,
    );
    sized(
        &folder.join("app/src-tauri/target/debug/app"),
        120 * 1024 + 17,
    );
    std::fs::hard_link(
        folder.join("app/src-tauri/target/debug/app"),
        folder.join("app/src-tauri/target/debug/deps/app-1a2b"),
    )
    .unwrap();
    sized(&folder.join("node_modules/a/b/index.js"), 40 * 1024 + 1);
    sized(&folder.join("src/main.rs"), 9000);
    sized(&folder.join(".claude/.cc-writes/x"), 10);
    std::os::unix::fs::symlink("/", folder.join("src/everything")).unwrap();
    let paths: Vec<PathBuf> = [
        "",
        "app/src-tauri/target",
        "node_modules",
        ".claude/.cc-writes",
    ]
    .iter()
    .map(|sub| {
        if sub.is_empty() {
            folder.clone()
        } else {
            folder.join(sub)
        }
    })
    .collect();

    let real = Du.kb(&paths);
    let fake = WalkingMeasure::default().kb(&paths);

    println!("du: {real:?}; the fake: {fake:?}");
    assert!(
        real.iter().all(Option::is_some),
        "du measured every path: {real:?}"
    );
    assert_eq!(
        real, fake,
        "the app's du and the test fake give the same figures"
    );
}

#[test]
fn the_disk_answers_a_size_with_room_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let (free, size) = FreeSpace.free(dir.path()).unwrap();
    println!("free {free} of {size} bytes");
    assert!(size > 0 && free <= size, "{free} of {size}");
}
