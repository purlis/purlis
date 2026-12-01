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

    let real = Du::default().kb(&paths);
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

// ---------------------------------------------------------------------------------------------
// D2 (#8162): the worker's `du` and the windows' signal.

/// A start that runs nothing and keeps each command line it was handed.
#[derive(Default)]
struct Spy(std::sync::Mutex<Vec<String>>);

impl purlis_core::background::Spawn for Spy {
    fn run(
        &self,
        command: &mut std::process::Command,
        _: &mut dyn FnMut(&mut dyn std::io::BufRead),
    ) -> std::io::Result<Option<i32>> {
        let line = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|part| part.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        self.0.lock().unwrap().push(line);
        Ok(Some(0))
    }
}

#[test]
fn the_measure_worker_spawns_du_in_the_background_class() {
    use purlis_core::background::Platform;
    let folder = PathBuf::from("/p/lane");
    let paths = [folder.clone(), folder.join("target")];
    for (platform, wrapper) in [
        (Platform::MacOs, "/usr/sbin/taskpolicy -b du "),
        (Platform::Linux, "ionice -t -c3 nice -n 19 du "),
    ] {
        let spy: &'static Spy = Box::leak(Box::default());
        let du = Du::spied(platform, spy);
        du.kb(&paths);
        let started = spy.0.lock().unwrap().clone();
        assert_eq!(started.len(), 1, "{platform:?}: one walk: {started:?}");
        assert!(
            started[0].starts_with(wrapper),
            "{platform:?}: every du the worker starts is wrapped: {started:?}"
        );
        assert!(started[0].ends_with("-kxP -d 1 -- /p/lane"), "{started:?}");
    }
}

#[test]
fn the_hidden_signal_follows_the_windows_both_ways() {
    let shown = purlis_core::measure::worker::Shown::new();
    assert!(!shown.every_hidden(), "a window is shown at the start");
    super::note_windows(&shown, [false, false]);
    assert!(shown.every_hidden(), "every window hidden");
    super::note_windows(&shown, [false, true]);
    assert!(!shown.every_hidden(), "one window shown again");
    super::note_windows(&shown, []);
    assert!(shown.every_hidden(), "no window at all is none shown");
}
