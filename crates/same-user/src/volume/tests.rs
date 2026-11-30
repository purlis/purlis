// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn a_uuid_is_written_lower_case_and_hyphenated() {
    let bytes = [
        0x20, 0x64, 0xF3, 0x11, 0x11, 0x6A, 0x48, 0x25, 0xB5, 0xCB, 0x38, 0x43, 0x7C, 0xAE, 0x39,
        0x30,
    ];
    assert_eq!(hyphenated(&bytes), "2064f311-116a-4825-b5cb-38437cae3930");
}

/// **A path that is not there has no volume** (#8359): the read fails closed, and the key then
/// holds no volume part, never a guess.
#[test]
fn a_path_that_is_not_there_has_no_volume() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(uuid_of(&dir.path().join("gone")), None);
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
    assert_eq!(uuid_of(&a), uuid_of(&b));
    #[cfg(target_os = "macos")]
    {
        let named = uuid_of(&a).expect("an APFS volume has a UUID");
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
