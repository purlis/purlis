// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A clearing cut short leaves no half home** (#10751): from the first byte that goes, nothing is
//! at the home's own name, and the next clearing deletes what was set aside.

use std::path::PathBuf;

use super::Bench;

/// What is in the folder of the cache homes and is no lock of a start.
fn there(bench: &Bench) -> Vec<PathBuf> {
    std::fs::read_dir(bench.data.join("cache-homes"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect()
}

#[test]
fn a_clearing_stopped_in_the_middle_leaves_nothing_a_chat_takes_for_a_home() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);

    // Stopped once the home is no longer at its name: in the middle of its deletion.
    let home = bench.home(&project);
    let went = purlis_core::sweep::caches::clear(
        &purlis_core::sweep::caches::Clears {
            data: &bench.data,
            now: bench.now(),
            limits: &purlis_core::sweep::Limits::default(),
            nobody: &|_| Ok(Box::new(())),
            stopped: &|| !home.exists(),
            heard: &|_| {},
        },
        &bench.pressure(),
        &mut || Ok(bench.room()),
    );

    assert_eq!(went.len(), 1);
    assert!(!home.exists());
    let left = there(&bench);
    assert_eq!(left.len(), 1, "some of it is still to delete");
    assert!(
        left[0]
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with(".removing-")
    );

    // The disk is low still, for another reason.
    bench.free.set(0);
    assert!(bench.look().is_empty());
    assert!(there(&bench).is_empty(), "the next clearing deletes it");
}

/// Go leaves its module cache read only.
#[test]
fn a_folder_a_tool_left_read_only_goes_too() {
    use std::os::unix::fs::PermissionsExt as _;
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let module = bench.home(&project).join("go-mod/example.com/m@v1/deep/er");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("m.go"), "package m").unwrap();
    for at in module.ancestors().take(4) {
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o555)).unwrap();
    }

    assert_eq!(bench.look(), [project]);
    assert!(there(&bench).is_empty());
}
