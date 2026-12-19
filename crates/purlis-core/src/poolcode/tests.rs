// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The rules of `pool-code.json` (D3, design §2), and its keys (#9346). The rules are read with
//! keys of their own, shaped as the keys are: one number whose safe value is its default, and one
//! choice whose safe value is not.

use super::*;
use std::os::unix::fs::PermissionsExt;

/// Why `key` has no measured record, where it has none (R-036).
fn no_record(key: &Key) -> Option<String> {
    let crate::poollimits::Measurement {
        on,
        found,
        chosen_because,
    } = key.measured;
    [on, found, chosen_because]
        .iter()
        .any(|said| said.trim().is_empty())
        .then(|| format!("{} has no measured record", key.name))
}

/// A number from 1 to 10, default 3; fewer tries protects nothing, so its safe value is 3.
const TRIES: Key = Key {
    name: "someTries",
    plain: "Some tries",
    help: "How many tries.",
    takes: "a whole number from 1 to 10",
    default: || serde_json::json!(3),
    safe: || serde_json::json!(3),
    accepts: |value| value.as_u64().is_some_and(|n| (1..=10).contains(&n)),
    choices: || (1..=10).map(|n| serde_json::json!(n)).collect(),
    measured: A_RECORD,
};

/// A choice, default `auto`, whose safe value is `link`.
const SOURCE: Key = Key {
    name: "someSource",
    plain: "Some source",
    help: "Where from.",
    takes: "auto or link",
    default: || serde_json::json!("auto"),
    safe: || serde_json::json!("link"),
    accepts: |value| matches!(value.as_str(), Some("auto" | "link")),
    choices: || vec![serde_json::json!("auto"), serde_json::json!("link")],
    measured: A_RECORD,
};

const A_RECORD: crate::poollimits::Measurement = crate::poollimits::Measurement {
    on: "a test",
    found: "what a test finds",
    chosen_because: "a test chose it",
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

/// R-035 (#9346): `codeTries` is a key from 1 to 10, named "Most tries of a code send", whose
/// default is 3 and whose safe value is its default, since fewer tries protects nothing: a pool
/// with no value, a value it does not take, and a file that cannot be read all give 3.
#[test]
fn code_tries_is_read_from_1_to_10_with_3_its_default_and_its_safe_value() {
    let key = KEYS
        .iter()
        .find(|key| key.name == "codeTries")
        .expect("codeTries is a key");
    assert_eq!(key.plain, "Most tries of a code send");
    assert_eq!((key.default)(), serde_json::json!(3));
    assert_eq!((key.safe)(), (key.default)());
    assert_eq!(
        (key.choices)(),
        (1..=10).map(|n| serde_json::json!(n)).collect::<Vec<_>>()
    );
    let config = tempfile::tempdir().unwrap();
    let tries = |pool: &str| read(config.path()).in_force(pool, "codeTries").unwrap();
    assert_eq!(
        tries("build-box"),
        InForce {
            value: serde_json::json!(3),
            from: Source::Default
        }
    );
    for n in [1, 7, 10] {
        put(
            config.path(),
            &format!(r#"{{"version": 1, "pools": {{"build-box": {{"codeTries": {n}}}}}}}"#),
        );
        assert_eq!(tries("build-box"), set(serde_json::json!(n)));
    }
    for bad in ["0", "11", "-1", "2.5", r#""3""#, "null", "true"] {
        put(
            config.path(),
            &format!(r#"{{"version": 1, "pools": {{"build-box": {{"codeTries": {bad}}}}}}}"#),
        );
        assert_eq!(
            tries("build-box"),
            not_read(key, NotRead::BadValue),
            "codeTries {bad}"
        );
    }
    put(config.path(), "not json");
    assert_eq!(
        tries("build-box"),
        InForce {
            value: serde_json::json!(3),
            from: Source::FileUnreadable
        }
    );
}

/// R-036 (#9346): every `pool-code.json` key has a measured record in `Measurement`'s shape,
/// checked from the first key; a key with no record is caught.
#[test]
fn every_pool_code_key_has_a_measured_record() {
    assert!(!READ.is_empty(), "checked from the first key");
    for key in READ.iter().chain(KEYS_HERE) {
        assert_eq!(no_record(key), None, "{}", key.name);
    }
    let unmeasured = Key {
        measured: crate::poollimits::Measurement {
            on: "",
            found: " ",
            chosen_because: "",
        },
        ..TRIES
    };
    assert_eq!(
        no_record(&unmeasured),
        Some("someTries has no measured record".to_owned())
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

/// R-019: an entry already there for a name is forgotten as a pool is added under it, a Docker
/// pool or a cluster pool, so the pool starts from defaults whatever left the entry (a removal
/// by an older purlis, or a file restored from elsewhere), and every other pool's stays.
#[test]
fn a_pool_added_under_a_name_with_an_entry_starts_from_defaults() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {
            "build-box": {"someTries": 7},
            "team": {"someSource": "link"},
            "laptop": {"someTries": 2}
        }}"#,
    );
    crate::runners::record_pool(
        config.path(),
        &crate::runners::tests::pool("build-box", crate::runners::Set::default()),
    )
    .unwrap();

    crate::runners::tests::a_cluster_pool_in(config.path());
    let team = crate::runners::cluster_pools(config.path())
        .unwrap()
        .remove(0);
    // Its record alone goes, as an older purlis's removal leaves it: the entry stays.
    std::fs::remove_file(crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE))
        .unwrap();
    crate::runners::record_cluster_pool_locked(
        config.path(),
        &team,
        &crate::runners::lock(config.path()),
    )
    .unwrap();

    assert_eq!(
        the_file(config.path()),
        serde_json::json!({"version": 1, "pools": {"laptop": {"someTries": 2}}})
    );
    let read = read_with(config.path(), KEYS_HERE);
    for pool in ["build-box", "team"] {
        for key in KEYS_HERE {
            assert_eq!(
                in_force(&read, pool, key),
                InForce {
                    value: (key.default)(),
                    from: Source::Default
                },
                "{pool}'s {}",
                key.name
            );
        }
    }
}

/// R-019: a removal while the file cannot be read (`0640` after a restore) leaves the pool's
/// entry, and a pool added under the name once the file is readable again starts from defaults.
#[test]
fn a_pool_removed_while_the_file_is_unreadable_and_added_again_starts_from_defaults() {
    let config = tempfile::tempdir().unwrap();
    let path = put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7}}}"#,
    );
    crate::runners::record_pool(
        config.path(),
        &crate::runners::tests::pool("build-box", crate::runners::Set::default()),
    )
    .unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7}}}"#,
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    crate::runners::forget_pool(config.path(), "build-box").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        in_force(&read_with(config.path(), KEYS_HERE), "build-box", &TRIES),
        set(serde_json::json!(7)),
        "the removal could not forget it"
    );

    crate::runners::record_pool(
        config.path(),
        &crate::runners::tests::pool("build-box", crate::runners::Set::default()),
    )
    .unwrap();
    assert_eq!(
        in_force(&read_with(config.path(), KEYS_HERE), "build-box", &TRIES),
        InForce {
            value: serde_json::json!(3),
            from: Source::Default
        }
    );
}

/// Every key accepts its own default and its own safe value, so a pool on either reads back as
/// set; the keys these tests make are held to it beside the keys this build ships.
#[test]
fn every_key_accepts_its_default_and_its_safe_value() {
    for key in READ.iter().chain(KEYS_HERE) {
        assert!((key.accepts)(&(key.default)()), "{}'s default", key.name);
        assert!((key.accepts)(&(key.safe)()), "{}'s safe value", key.name);
        let choices = (key.choices)();
        assert!(choices.contains(&(key.default)()), "{}'s choices", key.name);
        assert!(
            choices.contains(&(key.safe)()),
            "{}'s choices hold its safe value",
            key.name
        );
        for choice in choices {
            assert!((key.accepts)(&choice), "{}: {choice}", key.name);
        }
    }
}

/// A link at the file's name is not read, wherever it points, and is never written through:
/// every pool acts on safe values, and a removal or rename leaves what it points at as it was.
#[test]
fn a_link_at_the_files_name_is_unreadable_and_never_written_through() {
    let config = tempfile::tempdir().unwrap();
    let path = put(config.path(), "{}");
    std::fs::remove_file(&path).unwrap();
    let elsewhere = config.path().join("elsewhere.json");
    let text = r#"{"version": 1, "pools": {"build-box": {"someTries": 7}}}"#;
    std::fs::write(&elsewhere, text).unwrap();
    std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &path).unwrap();

    let read = read_with(config.path(), KEYS_HERE);
    assert!(
        matches!(&read.file, File::Unreadable(why) if why.contains("link")),
        "{:?}",
        read.file
    );
    assert_eq!(
        in_force(&read, "build-box", &TRIES).from,
        Source::FileUnreadable
    );
    crate::runners::forget_pool(config.path(), "build-box").unwrap();
    assert!(
        rename_locked(
            config.path(),
            "build-box",
            "big-box",
            &crate::runners::lock(config.path())
        )
        .is_err()
    );
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), text);
    assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
}

/// A file longer than [`AT_MOST`] is not read: every pool acts on safe values, and it is said.
#[test]
fn a_pool_code_file_longer_than_its_limit_is_unreadable() {
    let config = tempfile::tempdir().unwrap();
    let entry = r#""build-box": {"someTries": 7}"#;
    let padding = " ".repeat(usize::try_from(AT_MOST).unwrap());
    put(
        config.path(),
        &format!(r#"{{"version": 1, "pools": {{{entry}}}}}{padding}"#),
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert!(
        matches!(&read.file, File::Unreadable(why) if why.contains("longer than")),
        "{:?}",
        read.file
    );
    assert_eq!(
        in_force(&read, "build-box", &TRIES).from,
        Source::FileUnreadable
    );
}

/// A change that would leave the file longer than [`AT_MOST`] is refused, and the file stays as
/// it was: purlis never writes a file it would not read back.
#[test]
fn a_change_that_would_leave_the_file_past_its_limit_is_refused() {
    let config = tempfile::tempdir().unwrap();
    // Written compact, just within the limit; written as purlis writes, indented, past it.
    let shell = r#"{"version":1,"pools":{}}"#.len();
    let mut entries: Vec<String> = Vec::new();
    let mut length = shell;
    loop {
        let entry = format!(r#""pool-{}":{{"someTries":7}}"#, entries.len());
        let more = entry.len() + usize::from(!entries.is_empty());
        if (length + more) as u64 > AT_MOST {
            break;
        }
        length += more;
        entries.push(entry);
    }
    let text = format!(r#"{{"version":1,"pools":{{{}}}}}"#, entries.join(","));
    assert_eq!(text.len(), length);
    put(config.path(), &text);
    assert_eq!(read_with(config.path(), KEYS_HERE).file, File::Read);
    let refused = rename_locked(
        config.path(),
        "pool-0",
        "pool-renamed",
        &crate::runners::lock(config.path()),
    )
    .expect_err("past the limit");
    assert!(refused.to_string().contains("longer than"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(crate::machine::dir(config.path()).join(FILE)).unwrap(),
        text
    );
}

/// A config home keeping the Docker pool `build-box`, its largest code set to 2048 MiB.
fn a_machine_with_build_box() -> tempfile::TempDir {
    let config = tempfile::tempdir().unwrap();
    crate::runners::record_pool(
        config.path(),
        &crate::runners::tests::pool("build-box", crate::runners::Set::default()),
    )
    .unwrap();
    crate::runners::set_pool_limit(
        config.path(),
        "build-box",
        crate::poollimits::LimitId::CodeSize,
        Some(2048),
    )
    .unwrap();
    config
}

fn a_limit(id: crate::poollimits::LimitId, value: u64, from: &str) -> Shown {
    let limit = id.limit();
    Shown {
        key: limit.key,
        plain: limit.plain,
        value: limit.unit.said(value),
        from: from.to_owned(),
        limit: true,
    }
}

fn a_setting(key: &Key, value: &str, from: &str) -> Shown {
    Shown {
        key: key.name,
        plain: key.plain,
        value: value.to_owned(),
        from: from.to_owned(),
        limit: false,
    }
}

/// R-021, R-023 (#9343): the Code group in force is every code setting, then both code limits,
/// each with its value and where it comes from: the default, the person, or a value that could
/// not be read and so acts on its safe value.
#[test]
fn the_in_force_view_lists_every_code_setting_then_both_code_limits_with_their_origins() {
    use crate::poollimits::LimitId;
    let machine = a_machine_with_build_box();
    put(
        machine.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7, "someSource": "carrier pigeon"}}}"#,
    );
    let view = view_with(machine.path(), "build-box", KEYS_HERE).unwrap();
    assert_eq!(view.file, File::Read);
    assert_eq!(
        view.values,
        [
            a_setting(&TRIES, "7", "set by you"),
            a_setting(
                &SOURCE,
                "link",
                "could not be read, so purlis uses its safe value"
            ),
            a_limit(LimitId::CodeSize, 2048, "set by you"),
            a_limit(LimitId::CodeSendTime, 10, "the default"),
        ]
    );

    put(machine.path(), "not json");
    let view = view_with(machine.path(), "build-box", KEYS_HERE).unwrap();
    assert!(matches!(view.file, File::Unreadable(_)), "{:?}", view.file);
    assert_eq!(
        view.values[..2],
        [
            a_setting(
                &TRIES,
                "3",
                "the file could not be read, so purlis uses its safe value"
            ),
            a_setting(
                &SOURCE,
                "link",
                "the file could not be read, so purlis uses its safe value"
            ),
        ],
        "the limits are not in the file, and are read as ever"
    );
    assert_eq!(
        view.values[2],
        a_limit(LimitId::CodeSize, 2048, "set by you")
    );

    assert!(
        view_with(machine.path(), "elsewhere", KEYS_HERE)
            .unwrap_err()
            .contains("elsewhere")
    );
}

/// R-025 (#9343): on defaults, as a chat is shown it, every value is purlis's default.
#[test]
fn the_in_force_view_on_defaults_is_every_default() {
    use crate::poollimits::LimitId;
    assert_eq!(
        defaults().values,
        [
            a_setting(&KEYS[0], "3", "the default"),
            a_setting(&KEYS[1], "link", "the default"),
            a_limit(LimitId::CodeSize, 1024, "the default"),
            a_limit(LimitId::CodeSendTime, 10, "the default"),
        ]
    );
}

/// R-022 (#9343): Reset writes a fresh file, `0600`, with every pool on its defaults, where the
/// file cannot be read. So an entry a removal could not forget, as the file could not be read at
/// add or at removal, is gone with it (#9462).
#[test]
fn reset_writes_a_fresh_file_where_it_cannot_be_read() {
    let config = tempfile::tempdir().unwrap();
    let path = put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7}}}"#,
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert!(matches!(
        read_with(config.path(), KEYS_HERE).file,
        File::Unreadable(_)
    ));
    assert_eq!(reset(config.path()), Ok(Reset::Fresh));
    assert_eq!(
        the_file(config.path()),
        serde_json::json!({"version": 1, "pools": {}})
    );
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(read.file, File::Read);
    assert_eq!(in_force(&read, "build-box", &TRIES).from, Source::Default);

    put(config.path(), "not json");
    assert_eq!(reset(config.path()), Ok(Reset::Fresh));
    assert_eq!(read_with(config.path(), KEYS_HERE).file, File::Read);
}

/// R-022 (#9343): a file from a newer purlis is never reset, and one that can be read, or is not
/// there, is left as it is.
#[test]
fn reset_leaves_a_newer_or_a_readable_file_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(reset(config.path()), Ok(Reset::Readable));
    assert!(!crate::machine::dir(config.path()).join(FILE).exists());

    let readable = r#"{"version": 1, "pools": {"build-box": {"someTries": 7}}}"#;
    let path = put(config.path(), readable);
    assert_eq!(reset(config.path()), Ok(Reset::Readable));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), readable);

    let newer = r#"{"version": 2, "pools": {"build-box": {"someColour": "red"}}}"#;
    put(config.path(), newer);
    let why = reset(config.path()).unwrap_err();
    assert!(why.contains("newer purlis"), "{why}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
}

/// R-022 (#9343): `purlis pool code <pool> --reset` on a file that can be read forgets that pool's
/// entry alone, so its code settings return to their defaults; every other pool keeps its own,
/// and a file that is not there stays not there.
#[test]
fn a_pools_reset_on_a_readable_file_forgets_its_entry_alone() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(reset_pool(config.path(), "build-box"), Ok(Reset::Readable));
    assert!(!crate::machine::dir(config.path()).join(FILE).exists());

    put(
        config.path(),
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7}, "laptop": {"someTries": 2}}}"#,
    );
    assert_eq!(reset_pool(config.path(), "build-box"), Ok(Reset::Readable));
    assert_eq!(
        the_file(config.path()),
        serde_json::json!({"version": 1, "pools": {"laptop": {"someTries": 2}}})
    );
    let read = read_with(config.path(), KEYS_HERE);
    assert_eq!(in_force(&read, "build-box", &TRIES).from, Source::Default);
    assert_eq!(in_force(&read, "laptop", &TRIES), set(serde_json::json!(2)));
}

/// R-035 (#9346): setting a key writes the pool's entry, `0600`, making the file where there was
/// none, and keeps every other pool's entry and every key this build does not know.
#[test]
fn setting_a_key_writes_the_pools_entry_and_keeps_everything_else() {
    let machine = a_machine_with_build_box();
    let config = machine.path();
    set_with(config, "build-box", "someTries", "7", KEYS_HERE).unwrap();
    assert_eq!(
        the_file(config),
        serde_json::json!({"version": 1, "pools": {"build-box": {"someTries": 7}}})
    );
    let path = crate::machine::dir(config).join(FILE);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        in_force(&read_with(config, KEYS_HERE), "build-box", &TRIES),
        set(serde_json::json!(7))
    );

    put(
        config,
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7, "someColour": "red"}, "laptop": {"someTries": 2}}}"#,
    );
    set_with(config, "build-box", "someSource", " link ", KEYS_HERE).unwrap();
    set_with(config, "build-box", "someTries", " 3 ", KEYS_HERE).unwrap();
    assert_eq!(
        the_file(config),
        serde_json::json!({"version": 1, "pools": {
            "build-box": {"someTries": 3, "someColour": "red", "someSource": "link"},
            "laptop": {"someTries": 2},
        }})
    );

    // A newer purlis's file keeps its version and what this build does not know.
    put(
        config,
        r#"{"version": 2, "pools": {"build-box": {"someColour": "red"}}, "teams": {}}"#,
    );
    set_with(config, "build-box", "someTries", "5", KEYS_HERE).unwrap();
    assert_eq!(
        the_file(config),
        serde_json::json!({"version": 2, "pools": {"build-box": {"someColour": "red", "someTries": 5}}, "teams": {}})
    );
}

/// R-035 (#9346): a value the key does not take, a key this build does not know, a pool this
/// machine does not have and a file that cannot be read are each refused in words, and nothing is
/// written.
#[test]
fn a_set_that_cannot_be_made_is_refused_in_words_and_writes_nothing() {
    let machine = a_machine_with_build_box();
    let config = machine.path();
    for typed in ["0", "11", "three", "2.5", ""] {
        let why = set_with(config, "build-box", "someTries", typed, KEYS_HERE).unwrap_err();
        assert!(
            why.contains("Some tries takes a whole number from 1 to 10"),
            "{typed}: {why}"
        );
    }
    let why = set_with(config, "build-box", "noSuchKey", "3", KEYS_HERE).unwrap_err();
    assert!(why.contains("noSuchKey"), "{why}");
    assert!(why.contains("someTries, someSource"), "{why}");
    let why = set_with(config, "elsewhere", "someTries", "3", KEYS_HERE).unwrap_err();
    assert!(why.contains("elsewhere"), "{why}");
    assert!(!crate::machine::dir(config).join(FILE).exists());

    let path = put(config, "not json");
    let why = set_with(config, "build-box", "someTries", "3", KEYS_HERE).unwrap_err();
    assert!(why.contains("could not read pool-code.json"), "{why}");
    assert!(why.contains("--reset"), "{why}");
    assert!(
        !why.contains(&config.display().to_string()),
        "names the file, not where it is: {why}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
}

/// R-035 (#9346): resetting one key forgets that key alone, so it is on its default; the pool's
/// other keys stay, an entry left empty goes, and a file that cannot be read is refused and left.
#[test]
fn resetting_a_key_forgets_that_key_alone() {
    let machine = a_machine_with_build_box();
    let config = machine.path();
    reset_key_with(config, "build-box", "someTries", KEYS_HERE).unwrap();
    assert!(!crate::machine::dir(config).join(FILE).exists());

    put(
        config,
        r#"{"version": 1, "pools": {"build-box": {"someTries": 7, "someSource": "link"}, "laptop": {"someTries": 2}}}"#,
    );
    reset_key_with(config, "build-box", "someTries", KEYS_HERE).unwrap();
    assert_eq!(
        the_file(config),
        serde_json::json!({"version": 1, "pools": {"build-box": {"someSource": "link"}, "laptop": {"someTries": 2}}})
    );
    assert_eq!(
        in_force(&read_with(config, KEYS_HERE), "build-box", &TRIES).from,
        Source::Default
    );
    reset_key_with(config, "build-box", "someSource", KEYS_HERE).unwrap();
    assert_eq!(
        the_file(config),
        serde_json::json!({"version": 1, "pools": {"laptop": {"someTries": 2}}})
    );

    // A value it could not read is reset too: that is how it is put right.
    put(
        config,
        r#"{"version": 1, "pools": {"build-box": {"someTries": 70}}}"#,
    );
    reset_key_with(config, "build-box", "someTries", KEYS_HERE).unwrap();
    assert_eq!(
        the_file(config),
        serde_json::json!({"version": 1, "pools": {}})
    );

    assert!(
        reset_key_with(config, "build-box", "noSuchKey", KEYS_HERE)
            .unwrap_err()
            .contains("noSuchKey")
    );
    let path = put(config, "not json");
    let why = reset_key_with(config, "build-box", "someTries", KEYS_HERE).unwrap_err();
    assert!(why.contains("could not read pool-code.json"), "{why}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
}

/// Puts a file whose one pool, `build-box`, holds `entry`.
fn one_pool(config: &Path, entry: serde_json::Value) {
    put(
        config,
        &serde_json::json!({"version": 1, "pools": {"build-box": entry}}).to_string(),
    );
}

fn names(keys: &[Key]) -> Vec<&'static str> {
    keys.iter().map(|key| key.name).collect()
}

/// R-096, R-114 (#9361, #9364): `forgeFloor` and `forgeMargin` are read and have no control;
/// `codeSource` has one, and its two values are picked by their words.
#[test]
fn code_source_has_a_control_and_the_forge_bounds_have_none() {
    assert_eq!(
        names(READ),
        ["codeTries", "codeSource", "forgeFloor", "forgeMargin"]
    );
    assert_eq!(names(KEYS), ["codeTries", "codeSource"]);
    let config = tempfile::tempdir().unwrap();
    for key in ["forgeFloor", "forgeMargin"] {
        let refused = super::set(config.path(), "build-box", key, "8").unwrap_err();
        assert!(
            refused.contains("has no code setting named") && refused.contains(key),
            "{refused}"
        );
        assert!(reset_key(config.path(), "build-box", key).is_err(), "{key}");
    }
    assert!(!crate::machine::dir(config.path()).join(FILE).exists());
    assert_eq!(
        worded("codeSource", "auto"),
        "From the forge when it's faster"
    );
    assert_eq!(worded("codeSource", "link"), "Always over the link");
    assert_eq!(worded("codeTries", "3"), "3");
}

/// R-096 (#9361): `codeSource` is read with default `link` and safe value `link`: a pool with no
/// value, a value it does not take and a file that cannot be read all go over the link, and only
/// the person's `auto` acts as `auto`.
#[test]
fn code_source_is_read_with_default_link_and_safe_value_link() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let source = |config: &Path| read(config).code_source("build-box");
    let link = |from| InForce {
        value: serde_json::json!("link"),
        from,
    };

    let none = source(config);
    assert_eq!(none.acts, CodeSource::Link);
    assert_eq!(none.chosen, link(Source::Default));
    assert_eq!(none.held_to_link_by, None);

    one_pool(config, serde_json::json!({"codeSource": "auto"}));
    let auto = source(config);
    assert_eq!(auto.acts, CodeSource::Auto);
    assert_eq!(auto.chosen, set(serde_json::json!("auto")));
    assert_eq!(auto.held_to_link_by, None);

    one_pool(config, serde_json::json!({"codeSource": "link"}));
    let chosen = source(config);
    assert_eq!(chosen.acts, CodeSource::Link);
    assert_eq!(chosen.chosen, set(serde_json::json!("link")));

    for bad in [
        serde_json::json!("forge"),
        serde_json::json!(true),
        serde_json::json!({"auto": 1}),
    ] {
        one_pool(config, serde_json::json!({"codeSource": bad}));
        let unread = source(config);
        assert_eq!(unread.acts, CodeSource::Link, "{bad}");
        assert_eq!(
            unread.chosen,
            link(Source::CouldNotBeRead(NotRead::BadValue)),
            "{bad}"
        );
    }

    put(config, "not json");
    let unreadable = source(config);
    assert_eq!(unreadable.acts, CodeSource::Link);
    assert_eq!(unreadable.chosen, link(Source::FileUnreadable));
}

/// R-095 (#9361): `forgeFloor` and `forgeMargin` are values with measured records, not controls,
/// and an unreadable one makes `codeSource` act as `link` for that pool alone, saying which.
#[test]
fn an_unreadable_forge_floor_makes_code_source_act_as_link() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 1, "pools": {
            "build-box": {"codeSource": "auto", "forgeFloor": "lots"},
            "laptop": {"codeSource": "auto"}
        }}"#,
    );
    let codes = read(config.path());
    assert_eq!(codes.forge_bounds("build-box"), None);
    let source = codes.code_source("build-box");
    assert_eq!(source.acts, CodeSource::Link);
    assert_eq!(source.chosen, set(serde_json::json!("auto")));
    assert_eq!(source.held_to_link_by, Some("forgeFloor"));
    assert_eq!(codes.code_source("laptop").acts, CodeSource::Auto);
}

/// R-095 (#9361): as `forgeFloor`, an unreadable `forgeMargin` makes `codeSource` act as `link`;
/// on `link` already, nothing but the person holds it there.
#[test]
fn an_unreadable_forge_margin_makes_code_source_act_as_link() {
    let config = tempfile::tempdir().unwrap();
    one_pool(
        config.path(),
        serde_json::json!({"codeSource": "auto", "forgeMargin": 0.5}),
    );
    let source = read(config.path()).code_source("build-box");
    assert_eq!(source.acts, CodeSource::Link);
    assert_eq!(source.held_to_link_by, Some("forgeMargin"));

    one_pool(
        config.path(),
        serde_json::json!({"codeSource": "link", "forgeMargin": 0.5}),
    );
    let source = read(config.path()).code_source("build-box");
    assert_eq!(source.acts, CodeSource::Link);
    assert_eq!(source.held_to_link_by, None);
}

/// R-095 (#9361): `forgeFloor` is a whole number of MiB from 0 to 65,536 (the most Largest code
/// sent to a runner can be), default 64; `forgeMargin` a number from 1 to 100, default 1.5. Each is
/// read as the person wrote it, and a value either does not take costs only that key.
#[test]
fn forge_floor_and_margin_are_read_with_their_defaults() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(
        read(config.path()).forge_bounds("build-box"),
        Some(ForgeBounds {
            floor_mib: 64,
            margin: 1.5
        })
    );
    one_pool(
        config.path(),
        serde_json::json!({"forgeFloor": 32, "forgeMargin": 2}),
    );
    let codes = read(config.path());
    assert_eq!(
        codes.forge_bounds("build-box"),
        Some(ForgeBounds {
            floor_mib: 32,
            margin: 2.0
        })
    );
    assert!(codes.not_read("build-box").is_empty());

    let key = |name| READ.iter().find(|key| key.name == name).unwrap();
    let floor = key("forgeFloor");
    for takes in [serde_json::json!(0), serde_json::json!(65_536)] {
        assert!((floor.accepts)(&takes), "{takes}");
    }
    for refused in [
        serde_json::json!(-1),
        serde_json::json!(1.5),
        serde_json::json!(65_537),
        serde_json::json!("8"),
    ] {
        assert!(!(floor.accepts)(&refused), "{refused}");
    }
    let margin = key("forgeMargin");
    for takes in [
        serde_json::json!(1),
        serde_json::json!(1.25),
        serde_json::json!(100),
    ] {
        assert!((margin.accepts)(&takes), "{takes}");
    }
    for refused in [
        serde_json::json!(0.99),
        serde_json::json!(0),
        serde_json::json!(100.5),
        serde_json::json!("1.5"),
    ] {
        assert!(!(margin.accepts)(&refused), "{refused}");
    }
}

/// R-013, R-095 (#9341): the records of `forgeFloor` and `forgeMargin` name the forge fetch's run
/// they stand on, beside the link's rates B2 measured.
#[test]
fn the_forge_bounds_records_name_the_measured_fetch_and_the_links_rates() {
    for name in ["forgeFloor", "forgeMargin"] {
        let key = READ.iter().find(|key| key.name == name).unwrap();
        let record = key.measured;
        assert!(record.on.contains("49773484891"), "{name}: {}", record.on);
        assert!(
            record.found.contains("0.04")
                && record.found.contains("0.22")
                && record.found.contains("0.46"),
            "{name}: {}",
            record.found
        );
    }
}

/// R-095, R-096 (#9361): a file a newer purlis wrote (`version: 2`) is read where its keys are
/// known, the forge keys among them: its `codeSource`, `forgeFloor` and `forgeMargin` act as
/// written, an unreadable bound still holds `auto` to the link, and a key it adds costs nothing.
#[test]
fn a_newer_pool_code_file_is_read_for_the_forge_keys() {
    let config = tempfile::tempdir().unwrap();
    put(
        config.path(),
        r#"{"version": 2, "later": {}, "pools": {
            "build-box": {"codeSource": "auto", "forgeFloor": 32, "sendAhead": true},
            "laptop": {"codeSource": "auto", "forgeMargin": "wide"}
        }}"#,
    );
    let codes = read(config.path());
    assert_eq!(codes.file, File::Newer { version: 2 });
    let source = codes.code_source("build-box");
    assert_eq!(source.acts, CodeSource::Auto);
    assert_eq!(source.chosen, set(serde_json::json!("auto")));
    assert_eq!(
        codes.forge_bounds("build-box"),
        Some(ForgeBounds {
            floor_mib: 32,
            margin: 1.5
        })
    );
    assert!(codes.not_read("build-box").is_empty());
    let held = codes.code_source("laptop");
    assert_eq!(held.acts, CodeSource::Link);
    assert_eq!(held.held_to_link_by, Some("forgeMargin"));
}
