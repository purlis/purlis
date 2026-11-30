// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::*;
use crate::forge::gitcredential::{read_push_remotes, vouch, write_push_remotes};
use crate::sandbox::local::{self, clone_key, key_with, legacy_keys};

const PLACE: &str = "github.com/acme/api";

/// A clone at `<dir>/api`: a folder with a `.git` of its own, which is all a key reads.
fn clone_in(dir: &Path) -> PathBuf {
    let clone = dir.join("api");
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    crate::sandbox::real(&clone)
}

/// The clone's key as a build before #8359 wrote it, with `dev` as its device number.
fn key_under_device(clone: &Path, dev: u64) -> String {
    let folder = std::fs::symlink_metadata(clone).unwrap().ino();
    let git = std::fs::symlink_metadata(clone.join(".git")).unwrap().ino();
    key_with(
        clone,
        &format!("{dev}:{folder}"),
        Some(&format!("{dev}:{git}")),
    )
}

/// A device number the clone does not have now, among those [`legacy_keys`] tries: the volume
/// mounted in another order, as after a reboot.
fn another_device(clone: &Path) -> u64 {
    let now = std::fs::symlink_metadata(clone).unwrap().dev();
    if cfg!(target_os = "macos") {
        (0x0100_0000..0x0100_0000 + local::LEGACY_DEVICES)
            .find(|dev| *dev != now)
            .unwrap()
    } else {
        // Elsewhere only the device it has now is tried: the record was written under it.
        now
    }
}

fn trust_under(config: &Path, key: &str) {
    let mut recorded = read_push_remotes(config);
    recorded.insert(key.to_owned(), PLACE.to_owned());
    write_push_remotes(config, &recorded).unwrap();
}

/// **A changed device number keeps a clone's trust** (#8359): the record a build before the fix
/// kept under the device number the volume had then is moved to the key now, and the clone is
/// trusted at the same address.
#[test]
fn a_changed_device_number_keeps_the_clone_trusted() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    trust_under(
        config.path(),
        &key_under_device(&clone, another_device(&clone)),
    );
    assert!(
        !vouch::trusted(config.path(), &clone),
        "not read before it moves"
    );

    let moved = clone_records(config.path(), &clone);

    assert_eq!(moved.trusted, 1, "{moved:?}");
    assert!(vouch::trusted(config.path(), &clone));
    let recorded = read_push_remotes(config.path());
    assert_eq!(
        recorded.get(&clone_key(&clone)).map(String::as_str),
        Some(PLACE)
    );
    assert_eq!(recorded.len(), 1, "the older record is gone: {recorded:?}");
}

/// **The key now does not hold the device number** (#8359): two device numbers, one key.
#[test]
fn the_key_holds_no_device_number() {
    let dir = tempfile::tempdir().unwrap();
    let clone = clone_in(dir.path());
    let key = clone_key(&clone);
    assert!(!legacy_keys(&clone).contains(&key), "{key} is an older key");
}

/// **Another volume UUID with the same path and inodes is another clone**, never trusted: what
/// a disk with the same layout put at the same place would read as.
#[test]
fn another_volume_with_the_same_path_and_inodes_is_untrusted() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    let folder = std::fs::symlink_metadata(&clone).unwrap().ino();
    let git = std::fs::symlink_metadata(clone.join(".git")).unwrap().ino();
    let other = "00000000-0000-4000-8000-000000008359";
    let elsewhere = key_with(
        &clone,
        &format!("{other}:{folder}"),
        Some(&format!("{other}:{git}")),
    );
    assert_ne!(elsewhere, clone_key(&clone));
    trust_under(config.path(), &elsewhere);

    let moved = clone_records(config.path(), &clone);

    assert_eq!(moved, Moved::default());
    assert!(!vouch::trusted(config.path(), &clone));
}

/// **Only a record that is this clone's moves** (#8359): one of a folder made again at the same
/// path (other inodes), one of another clone, and one under a key no clone has all stay where
/// they are, untrusted.
#[test]
fn the_migration_moves_only_records_whose_path_and_inodes_match() {
    let (dir, other_dir, config) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let clone = clone_in(dir.path());
    let gone = key_under_device(&clone, another_device(&clone));
    // The folder made again at the same path: the same path, other inodes.
    std::fs::remove_dir_all(&clone).unwrap();
    let placeholder = dir.path().join("keep-the-inodes-taken");
    std::fs::create_dir_all(placeholder.join(".git")).unwrap();
    let clone = clone_in(dir.path());
    let another = clone_in(other_dir.path());
    let theirs = key_under_device(&another, another_device(&another));
    for key in [&gone, &theirs, &"0123456789abcdef".to_owned()] {
        trust_under(config.path(), key);
    }
    let before = read_push_remotes(config.path());

    let moved = clone_records(config.path(), &clone);

    assert_eq!(moved, Moved::default());
    assert!(!vouch::trusted(config.path(), &clone));
    assert_eq!(read_push_remotes(config.path()), before);
}

/// **A clone already trusted under its key now keeps that record**, and nothing older replaces
/// it.
#[test]
fn a_record_under_the_key_now_is_never_replaced() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    let mut recorded = read_push_remotes(config.path());
    recorded.insert(clone_key(&clone), "github.com/acme/now".to_owned());
    recorded.insert(
        key_under_device(&clone, another_device(&clone)),
        PLACE.to_owned(),
    );
    write_push_remotes(config.path(), &recorded).unwrap();

    clone_records(config.path(), &clone);

    assert_eq!(
        vouch::recorded_remote(config.path(), &clone).as_deref(),
        Some("github.com/acme/now")
    );
}

/// **Each store reads the clone under its key now once its records move** (#8359): the trust
/// list, the confirmed repos and the clone's own file.
#[test]
fn each_store_reads_the_new_key_after_the_move() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    let old = key_under_device(&clone, another_device(&clone));
    trust_under(config.path(), &old);
    let repos = crate::forge::confirmed::path(config.path());
    std::fs::create_dir_all(repos.parent().unwrap()).unwrap();
    std::fs::write(
        &repos,
        serde_json::json!({
            "version": 1,
            "repos": [{
                "clone_key": old,
                "kind": "github",
                "host": "github.com",
                "path": "acme/api",
                "repo_id": 8359,
                "account": "01ACCOUNT",
                "client_id": "Ov23li",
            }],
        })
        .to_string(),
    )
    .unwrap();
    let grants = crate::machine::dir(config.path()).join(local::MACHINE_GRANTS);
    std::fs::create_dir_all(&grants).unwrap();
    std::fs::write(grants.join(format!("{old}.json")), "{\"offer\":\"taken\"}").unwrap();
    assert!(
        crate::forge::confirmed::repos_of_clone(config.path(), &clone)
            .unwrap()
            .is_empty()
    );

    let moved = clone_records(config.path(), &clone);

    assert_eq!(
        moved,
        Moved {
            trusted: 1,
            confirmed: 1,
            files: 1
        }
    );
    assert!(vouch::trusted(config.path(), &clone));
    let confirmed = crate::forge::confirmed::repos_of_clone(config.path(), &clone).unwrap();
    assert_eq!(confirmed.len(), 1, "{confirmed:?}");
    assert_eq!(confirmed[0].account, "01ACCOUNT");
    let now = grants.join(format!("{}.json", clone_key(&clone)));
    assert_eq!(
        std::fs::read_to_string(now).unwrap(),
        "{\"offer\":\"taken\"}"
    );
    assert!(!grants.join(format!("{old}.json")).exists());
}

/// **The project's own folder is one of its clones** (its grants file and its trust are kept by
/// its key too), and a workspace's clones follow it.
#[test]
fn a_project_s_own_folder_is_among_its_clones() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        clones_of(dir.path()).first(),
        Some(&dir.path().to_path_buf())
    );
}

/// **A project's clones are moved once per run of the app** (#8359), never again on each look:
/// the window reads a project's clones at every open and switch, and a clone already moved has
/// nothing older left to move.
#[test]
fn a_project_s_clones_are_moved_once_per_run() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    assert_eq!(project(&clone, config.path()), Moved::default());

    trust_under(
        config.path(),
        &key_under_device(&clone, another_device(&clone)),
    );
    let before = read_push_remotes(config.path());

    assert_eq!(project(&clone, config.path()), Moved::default());
    assert_eq!(
        read_push_remotes(config.path()),
        before,
        "nothing was read again"
    );
}
