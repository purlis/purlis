// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::*;
use crate::forge::gitcredential::{read_push_remotes, vouch, write_push_remotes};
use crate::sandbox::local::{self, Seen, clone_key, clone_keys, key_from, key_with};

const PLACE: &str = "github.com/acme/api";

/// The volume a clone here is on where the machine's temporary folder is on one with no UUID (an
/// overlay in a container, a tmpfs, a btrfs subvolume). These tests are of the key a volume's
/// UUID makes, so without this they would be tests of the machine's disk (#10598).
const A_VOLUME: &str = "00000000-0000-4000-8000-000000010598";

/// A clone at `<dir>/api`: a folder with a `.git` of its own, which is all a key reads. Its
/// volume has a UUID: the machine's own, or [`A_VOLUME`] where that has none.
fn clone_in(dir: &Path) -> PathBuf {
    local::TEST_VOLUME_UUID_WHERE_NONE.with(|uuid| uuid.set(Some(A_VOLUME)));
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

/// A device number the clone does not have now, among those [`clone_keys`] tries: the volume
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

    let moved = clone_records(config.path(), &clone).unwrap();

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
    let (now, older) = clone_keys(&clone).unwrap();
    assert_eq!(now, key);
    assert!(!older.contains(&key), "{key} is an older key");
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

    let moved = clone_records(config.path(), &clone).unwrap();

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

    let moved = clone_records(config.path(), &clone).unwrap();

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

    clone_records(config.path(), &clone).unwrap();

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

    let moved = clone_records(config.path(), &clone).unwrap();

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

/// The clone's folder or `.git` as a key names it, on a volume whose UUID is `volume`.
fn seen_on(path: &Path, volume: Option<&str>) -> Seen {
    let meta = std::fs::symlink_metadata(path).unwrap();
    Seen {
        dev: meta.dev(),
        ino: meta.ino(),
        volume: volume.map(str::to_owned),
    }
}

/// **A clone on a volume with no UUID keeps the key it had before #8359** (round 2 of #8442): its
/// key holds `st_dev` beside each inode, as it did, so it is no weaker than before and none of its
/// records has to move. Only a volume with a UUID gets the key that survives a remount.
#[test]
fn a_clone_on_a_volume_with_no_uuid_keeps_its_key_from_before() {
    let dir = tempfile::tempdir().unwrap();
    let clone = clone_in(dir.path());
    let (folder, git) = (seen_on(&clone, None), seen_on(&clone.join(".git"), None));

    assert_eq!(
        key_from(&clone, Some(&folder), Some(&git)),
        key_under_device(&clone, folder.dev)
    );
    let named = "00000000-0000-4000-8000-000000008442";
    let (folder, git) = (
        seen_on(&clone, Some(named)),
        seen_on(&clone.join(".git"), Some(named)),
    );
    assert_ne!(
        key_from(&clone, Some(&folder), Some(&git)),
        key_under_device(&clone, folder.dev),
        "a volume with a UUID is named by it"
    );
}

/// The clone's own file under `key`, holding `body`.
fn grants_under(config: &Path, key: &str, body: &str) -> PathBuf {
    let grants = crate::machine::dir(config).join(local::MACHINE_GRANTS);
    std::fs::create_dir_all(&grants).unwrap();
    let file = grants.join(format!("{key}.json"));
    std::fs::write(&file, body).unwrap();
    file
}

/// **Once the key now has the clone's own file, the files under its older keys go** (round 2 of
/// #8442): the one moved, and every other older one of this clone, so no dead grants linger.
/// macOS alone tries more than one device number, so only there can a clone have two.
#[cfg(target_os = "macos")]
#[test]
fn moving_the_clone_s_own_file_takes_its_other_older_files_out() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    let dev_now = std::fs::symlink_metadata(&clone).unwrap().dev();
    let under_now = grants_under(
        config.path(),
        &key_under_device(&clone, dev_now),
        "{\"offer\":\"now\"}",
    );
    let under_another = grants_under(
        config.path(),
        &key_under_device(&clone, another_device(&clone)),
        "{\"offer\":\"before\"}",
    );
    let theirs = grants_under(config.path(), "0123456789abcdef", "{}");

    let moved = clone_records(config.path(), &clone).unwrap();

    assert_eq!(moved.files, 1, "{moved:?}");
    let to = under_now.with_file_name(format!("{}.json", clone_key(&clone)));
    assert_eq!(std::fs::read_to_string(to).unwrap(), "{\"offer\":\"now\"}");
    assert!(!under_now.exists() && !under_another.exists());
    assert!(theirs.exists(), "another clone's file stays");
}

/// **A clone whose key now has a file already keeps it, and its older files go**: nothing older
/// replaces it, and nothing older lingers beside it.
#[test]
fn a_file_under_the_key_now_stays_and_the_older_one_goes() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    let now = grants_under(config.path(), &clone_key(&clone), "{\"offer\":\"now\"}");
    let old = grants_under(
        config.path(),
        &key_under_device(&clone, another_device(&clone)),
        "{\"offer\":\"before\"}",
    );

    let moved = clone_records(config.path(), &clone).unwrap();

    assert_eq!(moved.files, 0, "{moved:?}");
    assert_eq!(std::fs::read_to_string(now).unwrap(), "{\"offer\":\"now\"}");
    assert!(!old.exists(), "the older file is taken out");
}

/// No volume UUID is read on this thread while this value lives.
struct NoVolumeUuid;

impl NoVolumeUuid {
    fn new() -> Self {
        local::TEST_NO_VOLUME_UUID.with(|no| no.set(true));
        Self
    }
}

impl Drop for NoVolumeUuid {
    fn drop(&mut self) {
        local::TEST_NO_VOLUME_UUID.with(|no| no.set(false));
    }
}

/// **A clone on a volume with no UUID takes no record from another device number's key** (round
/// 3 of #8442): its key holds `st_dev`, so a record under another device number with the same
/// path and inodes is another volume's, as it was before #8359, and stays where it is.
#[test]
fn a_no_uuid_clone_takes_no_record_from_another_device_number_s_key() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    let other = key_under_device(&clone, another_device(&clone));
    let _no_uuid = NoVolumeUuid::new();
    if other == clone_key(&clone) {
        // Elsewhere than macOS only the device number it has now is tried: nothing is another's.
        return;
    }
    trust_under(config.path(), &other);
    let before = read_push_remotes(config.path());

    let moved = clone_records(config.path(), &clone);

    assert_eq!(moved, None, "nothing is looked at");
    assert!(!vouch::trusted(config.path(), &clone));
    assert_eq!(read_push_remotes(config.path()), before);
}

/// **A clone whose volume UUID could not be read is not done for the run** (round 3 of #8442):
/// nothing was moved for it, so a later look in the same run, once the UUID reads, moves its
/// records.
#[test]
fn a_clone_whose_uuid_read_fails_migrates_once_it_reads() {
    let (dir, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let clone = clone_in(dir.path());
    trust_under(
        config.path(),
        &key_under_device(&clone, another_device(&clone)),
    );
    {
        let _no_uuid = NoVolumeUuid::new();
        assert_eq!(project(&clone, config.path()), Moved::default());
    }

    let moved = project(&clone, config.path());

    assert_eq!(moved.trusted, 1, "{moved:?}");
    assert!(vouch::trusted(config.path(), &clone));
}
