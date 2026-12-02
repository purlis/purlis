// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::os::unix::fs::MetadataExt;

use super::*;

#[test]
fn a_uuid_is_written_lower_case_and_hyphenated() {
    let bytes = [
        0x20, 0x64, 0xF3, 0x11, 0x11, 0x6A, 0x48, 0x25, 0xB5, 0xCB, 0x38, 0x43, 0x7C, 0xAE, 0x39,
        0x30,
    ];
    assert_eq!(hyphenated(&bytes), "2064f311-116a-4825-b5cb-38437cae3930");
}

/// **A path that is not there has no volume** (#8359): the read fails closed, never a guess.
#[test]
fn a_path_that_is_not_there_has_no_volume() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(uuid_of(&dir.path().join("gone"), 0), None);
}

/// **One folder and the folder beside it on the same volume name one volume**, and on macOS and
/// Linux with udev that volume has a name (on a system with none, both say so alike).
#[test]
fn two_folders_on_one_volume_name_the_same_volume() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let dev = |path: &Path| std::fs::symlink_metadata(path).unwrap().dev();
    assert_eq!(uuid_of(&a, dev(&a)), uuid_of(&b, dev(&b)));
    #[cfg(target_os = "macos")]
    {
        let named = uuid_of(&a, dev(&a)).expect("an APFS volume has a UUID");
        assert_eq!(named.len(), 36, "{named}");
        assert_eq!(named, named.to_ascii_lowercase(), "{named}");
    }
}

/// **The audited call refuses a path it cannot ask** (#8359): a missing path is an error return,
/// and so is one with a NUL in it, which never reaches the call.
#[cfg(target_os = "macos")]
#[test]
fn the_audited_call_answers_nothing_for_a_path_it_cannot_read() {
    assert_eq!(apple::read(Path::new("/no/such/volume/path/8359")), None);
    assert_eq!(apple::read(Path::new("bad\0path")), None);
    assert!(apple::read(Path::new("/")).is_some());
}

/// **udev's folder names a volume only by a block device that is the folder's `st_dev`**: a
/// missing folder, and an entry that is no block device, name none.
#[test]
fn udev_s_folder_names_no_volume_without_a_block_device_of_that_number() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(linux::by_uuid(&dir.path().join("by-uuid"), 1), None);
    let by_uuid = dir.path().join("by-uuid");
    std::fs::create_dir(&by_uuid).unwrap();
    let plain = dir.path().join("sda1");
    std::fs::write(&plain, "").unwrap();
    std::os::unix::fs::symlink(&plain, by_uuid.join("0B5E-1A2C")).unwrap();
    let dev = std::fs::metadata(&plain).unwrap().dev();
    assert_eq!(linux::by_uuid(&by_uuid, dev), None);
}

/// **Two volumes that share a device number each name their own volume** (#8359): on macOS the
/// system volume (`/`) and the data volume firmlinked into it (`/private/tmp`) report one
/// `st_dev`, so a UUID kept by `st_dev` would name the one asked second by the first one's UUID.
/// Runs where the two share a device number and have different UUIDs, which this Mac's do.
#[cfg(target_os = "macos")]
#[test]
fn two_volumes_with_one_device_number_each_name_their_own_volume() {
    let (system, data) = (Path::new("/"), Path::new("/private/tmp"));
    let dev = |path: &Path| std::fs::symlink_metadata(path).unwrap().dev();
    let (on_system, on_data) = (apple::read(system), apple::read(data));
    if dev(system) != dev(data) || on_system == on_data {
        eprintln!("`/` and `/private/tmp` do not share a device number here: nothing to test");
        return;
    }
    // The data volume asked first: a cache by `st_dev` would then answer `/` with its UUID.
    assert_eq!(
        uuid_of(data, dev(data)),
        on_data.map(|uuid| hyphenated(&uuid))
    );
    assert_eq!(
        uuid_of(system, dev(system)),
        on_system.map(|uuid| hyphenated(&uuid))
    );
}
