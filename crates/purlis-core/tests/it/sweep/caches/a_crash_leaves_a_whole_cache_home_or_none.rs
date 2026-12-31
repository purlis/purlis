// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A clearing cut short leaves no half home** (#10751): from the first byte that goes, nothing is
//! at the home's own name, and the next clearing deletes what was set aside.

use std::path::{Path, PathBuf};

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

/// A crash between the rename and the deletion: `project`'s caches are set aside, whole.
fn crashed(bench: &Bench, project: &Path) -> PathBuf {
    let home = bench.home(project);
    let key = home.file_name().unwrap().to_str().unwrap();
    let aside = home.with_file_name(format!(".removing-{key}"));
    std::fs::rename(&home, &aside).unwrap();
    aside
}

/// The start also has the cache homes swept on another thread, which may delete what was set aside
/// at any moment from then on, so nothing is said of that here.
#[test]
fn a_chat_that_starts_after_a_crash_gets_a_new_home_and_nothing_of_what_was_set_aside() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    crashed(&bench, &project);

    let started = bench.starts(&project);

    assert_eq!(started.root, bench.home(&project));
    assert!(started.root.is_dir());
    assert!(!started.root.join("npm/_cacache/cached").exists());
}

#[test]
fn what_a_crash_left_set_aside_is_never_a_projects_cache_and_a_later_look_deletes_it() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let aside = crashed(&bench, &project);
    // The home a chat made since, with no sweep of its own beside the look.
    bench.idle("idle", 1);
    assert!(aside.join("npm/_cacache/cached").is_file());

    assert!(bench.look().is_empty(), "it is nobody's caches");

    assert!(bench.has_its_caches(&project), "the new home stays");
    assert_eq!(there(&bench), [bench.home(&project)]);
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

/// A name that is not UTF-8, which Linux allows and a package may bring, below where the look
/// whether the caches are in use reads. Left behind, it would keep every later clearing of the
/// project's caches from setting them aside.
#[cfg(target_os = "linux")]
#[test]
fn a_file_whose_name_is_not_utf_8_goes_too_and_the_projects_next_caches_can_go() {
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::PermissionsExt as _;
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let theirs = bench.base.join("theirs");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("work"), "work").unwrap();
    let deep = bench
        .home(&project)
        .join("cargo/registry/src/i/c/tests/data/deep");
    let odd = |name: &'static [u8]| deep.join(std::ffi::OsStr::from_bytes(name));
    std::fs::create_dir_all(odd(b"folder-\xff")).unwrap();
    std::fs::write(odd(b"folder-\xff").join("in"), "in").unwrap();
    std::fs::write(odd(b"file-\xfe"), "a").unwrap();
    std::fs::write(odd(b"file-\xff"), "b").unwrap();
    // A plain name like one purlis might give, and a link out of the home.
    std::fs::write(deep.join("not-utf-8-0"), "c").unwrap();
    std::os::unix::fs::symlink(&theirs, odd(b"link-\xff")).unwrap();
    std::fs::set_permissions(&deep, std::fs::Permissions::from_mode(0o555)).unwrap();

    assert_eq!(bench.look(), std::slice::from_ref(&project));
    assert!(there(&bench).is_empty(), "all of it is deleted");
    assert!(theirs.join("work").is_file(), "no link is followed");

    bench.idle("idle", 39);
    assert_eq!(bench.look(), [project]);
}
