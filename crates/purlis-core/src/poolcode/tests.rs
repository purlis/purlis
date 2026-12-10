// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The rules of `pool-code.json` (D3, design §2). It ships with no key (P1), so these tests read
//! it with keys of their own, shaped as the keys to come are: one number whose safe value is its
//! default, and one choice whose safe value is not.

use super::*;
use std::os::unix::fs::PermissionsExt;

/// A number from 1 to 10, default 3; fewer tries protects nothing, so its safe value is 3.
const TRIES: Key = Key {
    name: "someTries",
    default: || serde_json::json!(3),
    safe: || serde_json::json!(3),
    accepts: |value| value.as_u64().is_some_and(|n| (1..=10).contains(&n)),
};

/// A choice, default `auto`, whose safe value is `link`.
const SOURCE: Key = Key {
    name: "someSource",
    default: || serde_json::json!("auto"),
    safe: || serde_json::json!("link"),
    accepts: |value| matches!(value.as_str(), Some("auto" | "link")),
};

const KEYS_HERE: &[Key] = &[TRIES, SOURCE];

/// Puts `text` as the file, `0600`, as purlis would leave it.
fn put(config: &Path, text: &str) -> std::path::PathBuf {
    let folder = crate::machine::dir(config);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = folder.join(FILE);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}

fn the_file(config: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(crate::machine::dir(config).join(FILE)).unwrap())
        .unwrap()
}

fn in_force(read: &PoolCodes, pool: &str, key: &Key) -> InForce {
    read.in_force(pool, key.name).expect("a key it knows")
}

fn set(value: serde_json::Value) -> InForce {
    InForce {
        value,
        from: Source::Person,
    }
}

fn not_read(key: &Key, why: NotRead) -> InForce {
    InForce {
        value: (key.safe)(),
        from: Source::CouldNotBeRead(why),
    }
}

/// R-014: each pool's settings are its own entry, keyed by its name as `runners.json` keeps it;
/// a pool with no entry, and a file that is not there, give every default.
#[test]
fn a_pools_code_settings_are_read_by_pool_name() {
    let config = tempfile::tempdir().unwrap();
    let none = read_with(config.path(), KEYS_HERE);
    assert_eq!(none.file, File::Absent);
    assert_eq!(
        in_force(&none, "build-box", &TRIES),
        InForce {
            value: serde_json::json!(3),
            from: Source::Default
        }
    );

    put(
        config.path(),
        r#"{"version": 1, "pools": {
            "build-box": {"someTries": 7},
            "laptop": {"someSource": "link"}
        }}"#,
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(read.file, File::Read);
    assert_eq!(
        in_force(&read, "build-box", &TRIES),
        set(serde_json::json!(7))
    );
    assert_eq!(in_force(&read, "build-box", &SOURCE).from, Source::Default);
    assert_eq!(
        in_force(&read, "laptop", &SOURCE),
        set(serde_json::json!("link"))
    );
    assert_eq!(in_force(&read, "laptop", &TRIES).from, Source::Default);
    assert_eq!(in_force(&read, "elsewhere", &TRIES).from, Source::Default);
    assert!(read.not_read("build-box").is_empty());
    assert_eq!(read.in_force("build-box", "noSuchKey"), None);
}

/// R-014: the file ships with no key; whatever a pool's entry holds is said not read.
#[test]
fn the_file_ships_with_no_key() {
    assert!(KEYS.is_empty());
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"codeTries": 3}}}"#,
    );
    let read = read(config.path());
    assert_eq!(read.file, File::Read);
    assert_eq!(
        read.not_read("build-box"),
        [("codeTries".to_owned(), NotRead::UnknownKey)]
    );
}

/// R-016: an unknown key costs only itself, which is said; every other key is read.
#[test]
fn an_unknown_key_costs_only_itself() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 5, "someColour": "red"}}}"#,
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(read.file, File::Read);
    assert_eq!(
        in_force(&read, "build-box", &TRIES),
        set(serde_json::json!(5))
    );
    assert_eq!(
        read.not_read("build-box"),
        [("someColour".to_owned(), NotRead::UnknownKey)]
    );
}

/// R-016: a bad value costs only its key, which acts on its safe value, not its default, and is
/// marked "could not be read".
#[test]
fn a_bad_value_costs_only_its_key_which_acts_on_its_safe_value() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 4, "someSource": "carrier pigeon"}}}"#,
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(
        in_force(&read, "build-box", &TRIES),
        set(serde_json::json!(4))
    );
    assert_eq!(
        in_force(&read, "build-box", &SOURCE),
        not_read(&SOURCE, NotRead::BadValue)
    );
    assert_eq!(in_force(&read, "build-box", &SOURCE).value, "link");
    assert_eq!(
        read.not_read("build-box"),
        [("someSource".to_owned(), NotRead::BadValue)]
    );
}

/// R-016: an unknown key and a bad value in one entry each cost only themselves, and another
/// pool's entry is read whole.
#[test]
fn an_unknown_key_and_a_bad_value_each_cost_only_themselves() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {
            "build-box": {"someTries": 0, "someSource": "auto", "someColour": "red"},
            "laptop": {"someTries": 2}
        }}"#,
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(
        in_force(&read, "build-box", &TRIES),
        not_read(&TRIES, NotRead::BadValue)
    );
    assert_eq!(
        in_force(&read, "build-box", &SOURCE),
        set(serde_json::json!("auto"))
    );
    assert_eq!(
        read.not_read("build-box"),
        [
            ("someColour".to_owned(), NotRead::UnknownKey),
            ("someTries".to_owned(), NotRead::BadValue),
        ]
    );
    assert_eq!(in_force(&read, "laptop", &TRIES), set(serde_json::json!(2)));
    assert!(read.not_read("laptop").is_empty());
}

/// R-016: a pool's entry that is not a table of keys costs that pool's keys, each on its safe
/// value, and no other pool's.
#[test]
fn an_entry_that_is_not_a_table_costs_only_its_pools_keys() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": [1, 2], "laptop": {"someTries": 2}}}"#,
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(read.file, File::Read);
    assert_eq!(
        in_force(&read, "build-box", &SOURCE),
        not_read(&SOURCE, NotRead::NotAnEntry)
    );
    assert_eq!(
        in_force(&read, "build-box", &TRIES),
        not_read(&TRIES, NotRead::NotAnEntry)
    );
    assert_eq!(in_force(&read, "laptop", &TRIES), set(serde_json::json!(2)));
}

/// R-017: a file that cannot be read, for each reason, makes every pool act on safe values, and
/// the reader says the file is unreadable.
#[test]
fn an_unreadable_pool_code_file_gives_safe_values_and_says_so() {
    for text in [
        "not json",
        "[]",
        r#"{"pools": {"build-box": {"someTries": 5}}}"#,
        r#"{"version": 0, "pools": {"build-box": {"someTries": 5}}}"#,
        r#"{"version": "1", "pools": {"build-box": {"someTries": 5}}}"#,
        r#"{"version": 1}"#,
        r#"{"version": 1, "pools": ["build-box"]}"#,
        r#"{"version": 1, "pools": {"build-box": {"someTries": 5}}, "extra": true}"#,
    ] {
        let config = tempfile::tempdir().unwrap();
        put(config.path(), text);
        let read = read_with(config.path(), KEYS_HERE);
        assert!(
            matches!(read.file, File::Unreadable(_)),
            "{text}: {:?}",
            read.file
        );
        for pool in ["build-box", "elsewhere"] {
            for key in KEYS_HERE {
                assert_eq!(
                    in_force(&read, pool, key),
                    InForce {
                        value: (key.safe)(),
                        from: Source::FileUnreadable
                    },
                    "{text}: {pool}'s {}",
                    key.name
                );
            }
        }
    }
}

/// R-017: a file another user could read or write is not read, as `runners.json` is not.
#[test]
fn a_pool_code_file_others_may_read_is_unreadable() {
    let config = tempfile::tempdir().unwrap();
    let path = put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 5}}}"#,
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let read = read_with(config.path(), KEYS_HERE);
    assert!(matches!(read.file, File::Unreadable(_)), "{:?}", read.file);
    assert_eq!(
        in_force(&read, "build-box", &TRIES).from,
        Source::FileUnreadable
    );
}

/// R-018: a file from a newer purlis is read where its keys are known, said newer, and its keys
/// this build does not know are not counted against it.
#[test]
fn a_newer_pool_code_file_is_read_where_known_and_said_newer() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 2, "teams": {}, "pools": {
            "build-box": {"someTries": 6, "someSource": "carrier pigeon", "someColour": "red"}
        }}"#,
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(read.file, File::Newer { version: 2 });
    assert_eq!(
        in_force(&read, "build-box", &TRIES),
        set(serde_json::json!(6))
    );
    assert_eq!(
        in_force(&read, "build-box", &SOURCE),
        not_read(&SOURCE, NotRead::BadValue)
    );
    assert_eq!(
        read.not_read("build-box"),
        [("someSource".to_owned(), NotRead::BadValue)]
    );
}

/// R-019: removing a pool removes its entry, and leaves every other pool's as it was.
#[test]
fn removing_a_pool_removes_its_entry() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7}, "laptop": {"someTries": 2}}}"#,
    );
    crate::runners::forget_pool(config.path(), "build-box").unwrap();
    assert_eq!(
        the_file(config.path()),
        serde_json::json!({"version": 1, "pools": {"laptop": {"someTries": 2}}})
    );
}

/// R-019: a pool added again under a removed pool's name starts from defaults.
#[test]
fn an_old_name_added_again_starts_from_defaults() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7, "someSource": "link"}}}"#,
    );
    let before = read_with(config.path(), KEYS_HERE);
    assert_eq!(
        in_force(&before, "build-box", &TRIES),
        set(serde_json::json!(7))
    );
    crate::runners::forget_pool(config.path(), "build-box").unwrap();
    let read = read_with(config.path(), KEYS_HERE);
    for key in KEYS_HERE {
        assert_eq!(
            in_force(&read, "build-box", key),
            InForce {
                value: (key.default)(),
                from: Source::Default
            }
        );
    }
}

/// R-019 and R-015: a rename carries the entry whole, a key this build does not know included,
/// and the file it writes is this user's alone, `0600`.
#[test]
fn a_rename_carries_the_entry_and_writes_the_file_0600() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7, "someColour": "red"}}}"#,
    );
    rename_locked(
        config.path(),
        "build-box",
        "big-box",
        &crate::runners::lock(config.path()),
    )
    .unwrap();
    assert_eq!(
        the_file(config.path()),
        serde_json::json!({"version": 1, "pools": {"big-box": {"someTries": 7, "someColour": "red"}}})
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(
        in_force(&read, "big-box", &TRIES),
        set(serde_json::json!(7))
    );
    assert_eq!(in_force(&read, "build-box", &TRIES).from, Source::Default);
    let mode = std::fs::metadata(crate::machine::dir(config.path()).join(FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// R-019: a file that cannot be read is left as it is by a removal and refused by a rename,
/// and a newer one keeps what this build does not know.
#[test]
fn a_removal_or_rename_leaves_an_unreadable_file_and_keeps_a_newer_ones_keys() {
    let config = tempfile::tempdir().unwrap();
    put(config.path(), "not json");
    crate::runners::forget_pool(config.path(), "build-box").unwrap();
    assert_eq!(
        std::fs::read_to_string(crate::machine::dir(config.path()).join(FILE)).unwrap(),
        "not json"
    );
    assert!(
        rename_locked(
            config.path(),
            "build-box",
            "big-box",
            &crate::runners::lock(config.path())
        )
        .is_err()
    );

    put(
        config.path(),
        r#"{"version": 2, "teams": {"a": 1}, "pools": {"build-box": {"x": 1}, "laptop": {"y": 2}}}"#,
    );
    crate::runners::forget_pool(config.path(), "laptop").unwrap();
    assert_eq!(
        the_file(config.path()),
        serde_json::json!({"version": 2, "teams": {"a": 1}, "pools": {"build-box": {"x": 1}}})
    );
}
