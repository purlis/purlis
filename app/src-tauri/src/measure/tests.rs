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

/// A `Measure` that counts its walks, answering 4 KiB a path.
#[derive(Default)]
struct Counted(std::sync::atomic::AtomicUsize);

impl Measure for Counted {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        vec![Some(4); paths.len()]
    }
}

#[test]
fn a_move_the_branch_watch_hears_marks_its_folder_in_its_projects_worker() {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use purlis_core::forge::budget::VirtualClock;
    use purlis_core::measure::worker::{Built, Shown, Worker};

    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    let lane = purlis_core::worktree::path_for(&plane, "alpha", "api", "lane").unwrap();
    std::fs::create_dir_all(lane.join("target")).unwrap();
    std::fs::write(lane.join("Cargo.toml"), "[package]\n").unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let walks = Arc::new(Counted::default());
    let begun = clock.waits_begun();
    let worker = Arc::new(
        Worker::start(Built {
            plane: plane.clone(),
            data: None,
            time: Arc::clone(&clock) as _,
            measure: Arc::clone(&walks) as _,
            // No disk: free space, read every minute where there is one, is D3's.
            volume: Arc::new(purlis_core::measure::Volumes::new()),
            shown: Shown::new(),
            limits: purlis_core::sweep::Limits::default(),
            changed: None,
            room: None,
            timer_fallback: false,
        })
        .unwrap(),
    );
    super::started(&worker);
    clock.until_waiting(begun + 1);
    let lane_folder = purlis_core::sweep::Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "lane".to_owned(),
    };
    let idle = |act: &dyn Fn()| {
        let begun = clock.waits_begun();
        act();
        clock.until_waiting(begun + 1);
    };
    idle(&|| worker.set_view_open(true));
    idle(&|| {
        worker.swept(
            &[(lane_folder.clone(), vec!["target/".to_owned()])].into(),
            &[],
        )
    });
    assert_eq!(walks.0.load(Ordering::SeqCst), 1, "the launch pass");

    super::branches_moved(&[crate::branchwatch::WatchedBranch {
        plane: crate::planes::PlaneId::saved_in_the_host(&plane),
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: Some("lane".to_owned()),
    }]);
    // A tell after it: the worker takes what it is told in order, so it has had the move.
    idle(&|| worker.set_view_open(true));
    assert_eq!(
        clock.waiting_for(),
        [30_000],
        "the folder is due after its quiet"
    );
    idle(&|| clock.advance(30_000));

    assert_eq!(
        walks.0.load(Ordering::SeqCst),
        2,
        "marked by the move, measured after its quiet"
    );
}
