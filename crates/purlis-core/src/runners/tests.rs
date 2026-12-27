// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::dockerpool::tests::{FakeDocker, ID, inspected, made};
use purlis_session_protocol::hostlink::LinkKey;

/// This desktop: its device id and the public half of the link key it links with.
static OURS: std::sync::LazyLock<Pinned> = std::sync::LazyLock::new(|| Pinned {
    device: "01JA0DESKT0P00000000000000".into(),
    key: LinkKey::generate().unwrap().public(),
});

fn answered(device: &str) -> Pinned {
    Pinned {
        device: device.into(),
        key: LinkKey::generate().unwrap().public(),
    }
}

fn other_made(name: &str, id: &str) -> Made {
    let first = made();
    Made {
        container: ContainerId::new(id).unwrap(),
        runner: Runner::new(
            name,
            first.runner.image().clone(),
            first.runner.user(),
            first.runner.home(),
        )
        .unwrap(),
    }
}

#[test]
fn a_kept_runner_is_read_back_as_it_was_paired() {
    let config = tempfile::tempdir().unwrap();
    let runner = answered("01JB0RUNNER0000000000000000");
    let kept = keep(config.path(), &made(), &runner, &OURS).unwrap();
    assert_eq!(read(config.path()).unwrap(), vec![kept.clone()]);
    assert_eq!(kept.pinned, runner);
    assert_eq!(kept.made, made());
    assert!(kept.paired > 1_700_000_000);
}

#[test]
fn the_kept_file_holds_the_ruled_keys_for_its_user_alone() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let path = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["version"], 1);
    let row = value["runners"][0].as_object().unwrap();
    let mut keys: Vec<&str> = row.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "container",
            "device",
            "home",
            "image",
            "key",
            "name",
            "paired",
            "pool",
            "user"
        ]
    );
    assert_eq!(row["pool"], "docker");
    assert_eq!(row["container"], ID);
    assert_eq!(row["user"], "10001:10001");
    assert_eq!(row["home"], "/home/purlis");
}

#[test]
fn a_second_answer_with_another_key_for_a_kept_runner_is_refused_and_the_pin_stays() {
    let config = tempfile::tempdir().unwrap();
    let first = answered("01JB0RUNNER0000000000000000");
    let kept = keep(config.path(), &made(), &first, &OURS).unwrap();
    for later in [
        answered("01JB0RUNNER0000000000000000"),
        answered("01JC0ANOTHER000000000000000"),
    ] {
        let refused = keep(config.path(), &made(), &later, &OURS).unwrap_err();
        assert_eq!(
            refused,
            Refused::KeyChanged {
                name: "first".into()
            }
        );
        assert!(
            refused.to_string().contains("remove the runner"),
            "{refused}"
        );
    }
    // Another container under the kept name is refused the same way.
    let elsewhere = other_made("first", &"a".repeat(64));
    assert!(matches!(
        keep(config.path(), &elsewhere, &first, &OURS),
        Err(Refused::KeyChanged { .. })
    ));
    assert_eq!(read(config.path()).unwrap(), vec![kept.clone()]);
    // The same answer again is the runner as it was kept.
    assert_eq!(keep(config.path(), &made(), &first, &OURS).unwrap(), kept);
}

#[test]
fn a_runner_answering_another_runners_or_this_machines_device_id_or_key_is_not_kept() {
    let config = tempfile::tempdir().unwrap();
    let first = answered("01JB0RUNNER0000000000000000");
    keep(config.path(), &made(), &first, &OURS).unwrap();
    let second = other_made("second", &"b".repeat(64));
    let same_key = Pinned {
        device: "01JC0SECOND0000000000000000".into(),
        key: first.key,
    };
    for refused in [
        answered("01JB0RUNNER0000000000000000"),
        same_key,
        answered(&OURS.device),
    ] {
        assert!(
            matches!(
                keep(config.path(), &second, &refused, &OURS),
                Err(Refused::Other(_))
            ),
            "{refused:?} was kept"
        );
    }
    assert_eq!(read(config.path()).unwrap().len(), 1);
}

/// A device id is a ULID, which reads the same in either case, so two spellings of one id
/// differing only in case are one id to every check [`keep`] makes (#2741).
#[test]
fn device_ids_differing_only_in_case_are_one_id() {
    let config = tempfile::tempdir().unwrap();
    let first = answered("01JB0RUNNER0000000000000000");
    let kept = keep(config.path(), &made(), &first, &OURS).unwrap();
    // The kept runner answering its own id in lower case, with its own key, is as it was kept.
    let lower = Pinned {
        device: first.device.to_ascii_lowercase(),
        key: first.key,
    };
    assert_eq!(keep(config.path(), &made(), &lower, &OURS).unwrap(), kept);
    // Another runner answering the first one's id, or this desktop's, in lower case is refused.
    let second = other_made("second", &"b".repeat(64));
    for refused in [
        answered(&first.device.to_ascii_lowercase()),
        answered(&OURS.device.to_ascii_lowercase()),
    ] {
        assert!(
            matches!(
                keep(config.path(), &second, &refused, &OURS),
                Err(Refused::Other(_))
            ),
            "{refused:?} was kept"
        );
    }
    assert_eq!(read(config.path()).unwrap(), vec![kept]);
}

/// A runner that answers with this desktop's own link key is refused, and nothing is kept
/// (#2683): the key is the one this desktop presents on its links.
#[test]
fn a_runner_answering_this_desktops_own_link_key_is_not_kept() {
    let config = tempfile::tempdir().unwrap();
    let ours_again = Pinned {
        device: "01JB0RUNNER0000000000000000".into(),
        key: OURS.key,
    };
    let refused = keep(config.path(), &made(), &ours_again, &OURS).unwrap_err();
    assert!(
        matches!(&refused, Refused::Other(why) if why.contains("this machine's own link key")),
        "{refused}"
    );
    assert!(read(config.path()).unwrap().is_empty());
}

#[test]
fn a_kept_file_of_another_shape_is_refused_and_never_replaced() {
    let config = tempfile::tempdir().unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    for text in [
        "not json".to_owned(),
        serde_json::json!({ "version": 2, "runners": [] }).to_string(),
        serde_json::json!({ "version": 1, "runners": [{ "name": "first" }] }).to_string(),
    ] {
        folder
            .replace_file(crate::machine::RUNNERS_FILE, text.as_bytes())
            .unwrap();
        assert!(read(config.path()).is_err(), "{text} was read");
        assert!(
            keep(
                config.path(),
                &made(),
                &answered("01JB0RUNNER0000000000000000"),
                &OURS
            )
            .is_err()
        );
        let there =
            std::fs::read_to_string(folder.path().join(crate::machine::RUNNERS_FILE)).unwrap();
        assert_eq!(there, text, "the file was replaced");
    }
}

#[test]
fn removing_a_runner_unpairs_it_removes_its_container_and_volume_and_forgets_it() {
    let config = tempfile::tempdir().unwrap();
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let fake = FakeDocker::new(&inspected());
    let asked = std::cell::Cell::new(false);
    let unpair = |kept: &Kept| {
        assert_eq!(kept.name(), "first");
        asked.set(true);
        Ok(())
    };
    let removed = remove(config.path(), &fake.docker(), "first", Some(&unpair)).unwrap();
    assert!(asked.get());
    assert_eq!(removed.peer, Some(Ok(())));
    assert_eq!(removed.left(), None);
    assert!(removed.forgotten);
    assert!(read(config.path()).unwrap().is_empty());
    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rm --force --volumes {ID}")),
        "{log}"
    );
    assert!(
        log.contains("volume rm --force purlis-runner-first-home"),
        "{log}"
    );
}

#[test]
fn a_runner_whose_link_is_down_is_still_removed_with_its_container() {
    let config = tempfile::tempdir().unwrap();
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let fake = FakeDocker::new(&inspected());
    let removed = remove(config.path(), &fake.docker(), "first", None).unwrap();
    assert_eq!(removed.peer, None);
    assert!(removed.forgotten);
    // A peer that could not be taken out goes with the container's home.
    let failing = |_: &Kept| Err("the link ended".to_owned());
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let removed = remove(config.path(), &fake.docker(), "first", Some(&failing)).unwrap();
    assert!(removed.forgotten && removed.left().is_none(), "{removed:?}");
}

#[test]
fn a_removal_that_fails_says_what_is_left_and_keeps_the_runner_to_remove_again() {
    let config = tempfile::tempdir().unwrap();
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let fake = FakeDocker::new(&inspected());
    fake.set("rm-fails-volume", "1");
    fake.set("volumes", "purlis-runner-first-home\n");
    let removed = remove(config.path(), &fake.docker(), "first", None).unwrap();
    assert!(!removed.forgotten);
    let left = removed.left().expect("what is left is said");
    assert!(
        left.contains("docker volume rm --force purlis-runner-first-home"),
        "{left}"
    );
    assert!(left.contains("removed again"), "{left}");
    assert_eq!(read(config.path()).unwrap().len(), 1);

    std::fs::remove_file(fake.docker().program().with_file_name("rm-fails-volume")).unwrap();
    let removed = remove(config.path(), &fake.docker(), "first", None).unwrap();
    assert!(removed.forgotten, "{removed:?}");
}

/// **An engine that changes between the check and the act is not acted on** (#4325): a removal
/// by name reads which engine answers again just before it removes anything, and keeps the
/// runner to remove again where another one answers by then.
#[test]
fn a_removal_acts_on_nothing_when_another_engine_answers_by_the_time_it_acts() {
    let config = tempfile::tempdir().unwrap();
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    {
        let locked = lock(config.path());
        note_locked(
            config.path(),
            "first",
            |kept| kept.engine = Some("engine-a".to_owned()),
            &locked,
        )
        .unwrap();
    }
    let fake = FakeDocker::new(&inspected());
    fake.set("engine", "engine-a\n");
    // Docker is pointed at another engine after the check, while the desktop is unpaired.
    let switched = |_: &Kept| {
        fake.set("engine", "engine-b\n");
        Ok(())
    };

    let removed = remove(config.path(), &fake.docker(), "first", Some(&switched)).unwrap();

    let log = fake.file("log");
    assert!(
        !log.contains(" rm "),
        "removed by name on another engine: {log}"
    );
    assert!(!removed.forgotten);
    let left = removed.left().expect("what is left is said");
    assert!(left.contains("engine-b"), "{left}");
    assert!(left.contains("removed again"), "{left}");
    assert_eq!(read(config.path()).unwrap().len(), 1);
}

/// A runner kept as `first`, made on Docker engine `engine-a`.
fn kept_on_engine_a(config: &Path) {
    keep(
        config,
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let locked = lock(config);
    note_locked(
        config,
        "first",
        |kept| kept.engine = Some("engine-a".to_owned()),
        &locked,
    )
    .unwrap();
}

/// **A runner left on another engine is remembered** (#2587): its row goes, so its pool can be
/// removed, and what it was made as is kept with the engine that holds it.
#[test]
fn a_runner_left_on_another_engine_is_remembered_with_the_engine_that_holds_it() {
    let config = tempfile::tempdir().unwrap();
    kept_on_engine_a(config.path());
    let fake = FakeDocker::new(&inspected());
    fake.set("engine", "engine-b\n");

    let removed = remove(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(removed.forgotten, "{removed:?}");
    assert!(read(config.path()).unwrap().is_empty());
    let left = left::read(config.path()).unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0].made, made());
    assert_eq!(left[0].pool, "first");
    assert_eq!(left[0].engine, "engine-a");
    assert!(left[0].since > 1_700_000_000);
    assert_eq!(left[0].volume(), "purlis-runner-first-home");
    assert!(
        removed.left().unwrap().contains("purlis pool left-behind"),
        "{removed:?}"
    );
}

/// **A runner left behind keeps the names its container and home were made under** (#8473,
/// #7192): a runner a desktop made carries its tag, and one kept from before tags keeps its home's
/// earlier name, so its home volume read back from the record is the one on that engine, which
/// the window, `purlis pool left-behind` and its `--remove` all name.
#[test]
fn a_runner_left_behind_reads_back_its_tagged_home_volume() {
    for (tag, home) in [
        (Some("0a1b2c3d"), None),
        (Some("0a1b2c3d"), Some("purlis-runner-first-home")),
    ] {
        let config = tempfile::tempdir().unwrap();
        kept_on_engine_a(config.path());
        let locked = lock(config.path());
        note_locked(
            config.path(),
            "first",
            |kept| {
                kept.made.runner = kept
                    .made
                    .runner
                    .clone()
                    .named_as_kept(tag.map(str::to_owned), home.map(str::to_owned));
            },
            &locked,
        )
        .unwrap();
        drop(locked);
        let made = named(config.path(), "first").unwrap().unwrap().made;
        let fake = FakeDocker::new(&inspected());
        fake.set("engine", "engine-b\n");

        remove(config.path(), &fake.docker(), "first", None).unwrap();

        let left = left::read(config.path()).unwrap();
        assert_eq!(left[0].made, made, "{tag:?} {home:?}");
        assert_eq!(left[0].volume(), made.runner.volume(), "{tag:?} {home:?}");
    }
    // Tagged and kept as made: its home is under its tag.
    let tagged = made()
        .runner
        .named_as_kept(Some("0a1b2c3d".to_owned()), None);
    assert_eq!(tagged.volume(), "purlis-runner-first-0a1b2c3d-home");
}

#[test]
fn the_record_of_runners_left_behind_holds_the_ruled_keys_for_its_user_alone() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    kept_on_engine_a(config.path());
    let fake = FakeDocker::new(&inspected());
    fake.set("engine", "engine-b\n");
    remove(config.path(), &fake.docker(), "first", None).unwrap();

    let path = crate::machine::dir(config.path()).join(left::FILE);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["version"], 1);
    let row = value["runners"][0].as_object().unwrap();
    let mut keys: Vec<&str> = row.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "container",
            "engine",
            "home",
            "image",
            "name",
            "pool",
            "since",
            "user"
        ]
    );
    assert_eq!(row["container"], ID);
    assert_eq!(row["engine"], "engine-a");
}

/// **A home removed with its runner left behind is held no more** (#8531): once `purlis pool
/// left-behind --remove` has removed it, nothing holds a chat's conversation there, and a chat
/// marked with it reads as ended with its runner. Until then it is held.
#[test]
fn a_home_removed_with_its_runner_left_behind_is_held_no_more() {
    let config = tempfile::tempdir().unwrap();
    kept_on_engine_a(config.path());
    let fake = FakeDocker::new(&inspected());
    fake.set("engine", "engine-b\n");
    remove(config.path(), &fake.docker(), "first", None).unwrap();
    assert_eq!(
        left::holds_home(config.path(), "purlis-runner-first-home", None),
        Some(true),
        "held while left behind"
    );
    assert_eq!(
        left::holds_home(config.path(), "purlis-runner-other-home", None),
        Some(false),
        "no other home is"
    );

    fake.set("engine", "engine-a\n");
    left::remove(config.path(), &fake.docker()).unwrap();

    assert_eq!(
        left::holds_home(config.path(), "purlis-runner-first-home", None),
        Some(false)
    );
}

/// **Whether a home is held says nothing where the runners left behind can't be read** (#8531):
/// a mark is kept rather than read as gone on a list nobody could read.
#[test]
fn whether_a_home_is_held_is_unknown_where_the_runners_left_behind_cannot_be_read() {
    let config = tempfile::tempdir().unwrap();
    let path = crate::machine::dir(config.path()).join(left::FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "not json").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    assert_eq!(
        left::holds_home(config.path(), "purlis-runner-first-home", None),
        None
    );
}

/// **A home name a new runner reuses after `--remove` is not held for a chat marked with the old
/// one** (#8581): `purlis pool left-behind --remove` forgets the runner, so its pool's own name is
/// free again, and a new runner of it left behind too has the same home name on a volume holding
/// another conversation. A mark names the container it was left in, and only that one holds it.
#[test]
fn a_home_name_reused_after_its_runner_was_removed_is_not_held_for_the_old_mark() {
    let config = tempfile::tempdir().unwrap();
    kept_on_engine_a(config.path());
    let fake = FakeDocker::new(&inspected());
    fake.set("engine", "engine-b\n");
    remove(config.path(), &fake.docker(), "first", None).unwrap();
    let old = made().container.as_str().to_owned();
    fake.set("engine", "engine-a\n");
    left::remove(config.path(), &fake.docker()).unwrap();
    let again = other_made("first", &"c".repeat(64));
    keep(
        config.path(),
        &again,
        &answered("01JB0RUNNER0000000000000001"),
        &OURS,
    )
    .unwrap();
    note_locked(
        config.path(),
        "first",
        |kept| kept.engine = Some("engine-a".to_owned()),
        &lock(config.path()),
    )
    .unwrap();
    fake.set("engine", "engine-b\n");
    remove(config.path(), &fake.docker(), "first", None).unwrap();
    let home = "purlis-runner-first-home";

    assert_eq!(
        left::holds_home(config.path(), home, Some(&old)),
        Some(false),
        "the old conversation went with --remove"
    );
    assert_eq!(
        left::holds_home(config.path(), home, Some(again.container.as_str())),
        Some(true),
        "the new runner's is there"
    );
    assert_eq!(
        left::holds_home(config.path(), home, None),
        Some(true),
        "a mark from before containers were noted is judged by its home"
    );
}

/// **Whether a home is held says nothing where there is no record of runners left behind**
/// (#8581): `purlis pool left-behind --remove` writes an empty list rather than deleting it, so
/// a missing file is a config folder wiped or swapped, not a home removed, and a chat's mark is
/// kept rather than dropped for good.
#[test]
fn whether_a_home_is_held_is_unknown_where_there_is_no_record_of_runners_left_behind() {
    let config = tempfile::tempdir().unwrap();

    assert_eq!(
        left::holds_home(config.path(), "purlis-runner-first-home", None),
        None
    );
    assert!(
        left::read(config.path()).unwrap().is_empty(),
        "listed as none"
    );
}

/// **A runner left behind is removed once Docker answers as its engine again**, and only then
/// forgotten; until then nothing is removed by name on another engine.
#[test]
fn a_runner_left_behind_is_removed_once_docker_answers_as_its_engine_again() {
    let config = tempfile::tempdir().unwrap();
    kept_on_engine_a(config.path());
    let fake = FakeDocker::new(&inspected());
    fake.set("engine", "engine-b\n");
    remove(config.path(), &fake.docker(), "first", None).unwrap();

    let still = left::remove(config.path(), &fake.docker()).unwrap();
    assert_eq!(still.len(), 1);
    let why = still[0].1.as_ref().unwrap_err();
    assert!(
        why.contains("engine-b") && why.contains("engine-a"),
        "{why}"
    );
    assert!(
        !fake.file("log").contains(" rm "),
        "removed by name on another engine: {}",
        fake.file("log")
    );
    assert_eq!(left::read(config.path()).unwrap().len(), 1);

    fake.set("engine", "engine-a\n");
    let gone = left::remove(config.path(), &fake.docker()).unwrap();

    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].1, Ok(()));
    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rm --force --volumes {ID}")),
        "{log}"
    );
    assert!(
        log.contains("volume rm --force purlis-runner-first-home"),
        "{log}"
    );
    assert!(left::read(config.path()).unwrap().is_empty());
}

/// **Where the record of runners left behind does not read, a runner on another engine stays
/// kept** and the record is left as it is: it is in one record or the other.
#[test]
fn a_runner_on_another_engine_stays_kept_where_the_record_of_those_left_does_not_read() {
    let config = tempfile::tempdir().unwrap();
    kept_on_engine_a(config.path());
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    folder
        .replace_file(left::FILE, b"{\"version\": 2}")
        .unwrap();
    let fake = FakeDocker::new(&inspected());
    fake.set("engine", "engine-b\n");

    assert!(remove(config.path(), &fake.docker(), "first", None).is_err());

    assert_eq!(read(config.path()).unwrap().len(), 1);
    assert_eq!(
        std::fs::read_to_string(folder.path().join(left::FILE)).unwrap(),
        "{\"version\": 2}"
    );
}

#[test]
fn removing_a_runner_that_is_not_kept_is_refused() {
    let config = tempfile::tempdir().unwrap();
    let fake = FakeDocker::new(&inspected());
    assert!(remove(config.path(), &fake.docker(), "first", None).is_err());
    assert_eq!(fake.file("log"), "");
}

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

pub(crate) fn pool(name: &str, set: Set) -> Pool {
    Pool::new(name, Image::pinned(IMAGE).unwrap(), set).unwrap()
}

fn the_file(config: &Path) -> serde_json::Value {
    let path = crate::machine::dir(config).join(crate::machine::RUNNERS_FILE);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn a_pool_is_kept_with_the_limits_the_person_set_and_purlis_defaults_for_the_rest() {
    let config = tempfile::tempdir().unwrap();
    let set = Set {
        millicpus: Some(1500),
        memory_mib: Some(2048),
        ..Set::default()
    };
    record_pool(config.path(), &pool("builds", set)).unwrap();
    let pools = pools(config.path()).unwrap();
    assert_eq!(pools, vec![pool("builds", set)]);
    let limits = pools[0].limits();
    assert_eq!(
        (
            limits.millicpus(),
            limits.memory_mib(),
            limits.pids(),
            limits.tmp_mib()
        ),
        (1500, 2048, 1024, 1024)
    );
}

#[test]
fn a_pool_is_written_with_the_ruled_keys_and_only_the_limits_the_person_set() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool(
            "builds",
            Set {
                millicpus: Some(1500),
                processes: Some(512),
                ..Set::default()
            },
        ),
    )
    .unwrap();
    record_pool(config.path(), &pool("plain", Set::default())).unwrap();
    let file = the_file(config.path());
    assert_eq!(file["version"], 1);
    assert_eq!(file["runners"], serde_json::json!([]));
    assert_eq!(
        file["pools"],
        serde_json::json!([
            { "name": "builds", "kind": "docker", "image": IMAGE, "cpus": 1.5, "processes": 512 },
            { "name": "plain", "kind": "docker", "image": IMAGE },
        ])
    );
}

#[test]
fn a_pools_own_time_before_its_runner_suspends_is_kept_and_a_day_is_left_out() {
    let config = tempfile::tempdir().unwrap();
    let set = Set {
        suspend_after: Some(std::time::Duration::from_secs(90 * 60)),
        ..Set::default()
    };
    record_pool(config.path(), &pool("nightly", set)).unwrap();
    record_pool(config.path(), &pool("plain", Set::default())).unwrap();
    assert_eq!(
        the_file(config.path())["pools"],
        serde_json::json!([
            { "name": "nightly", "kind": "docker", "image": IMAGE, "suspendAfter": "90m" },
            { "name": "plain", "kind": "docker", "image": IMAGE },
        ])
    );
    let pools = pools(config.path()).unwrap();
    assert_eq!(pools[0].set(), set);
    assert_eq!(
        pools[0].suspend_after(),
        std::time::Duration::from_secs(5400)
    );
    assert_eq!(
        pools[1].suspend_after(),
        std::time::Duration::from_secs(86_400)
    );
    // A day said in so many words is the default, and left out as one.
    let a_day = Set {
        suspend_after: Some(std::time::Duration::from_secs(86_400)),
        ..Set::default()
    };
    assert_eq!(pool("daily", a_day).set(), Set::default());
}

#[test]
fn a_pools_suspend_after_is_read_as_the_person_spelled_it_in_hours() {
    let config = tempfile::tempdir().unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let text = serde_json::json!({
        "version": 1,
        "runners": [],
        "pools": [{ "name": "builds", "kind": "docker", "image": IMAGE, "suspendAfter": "12h" }],
    })
    .to_string();
    folder
        .replace_file(crate::machine::RUNNERS_FILE, text.as_bytes())
        .unwrap();
    assert_eq!(
        pools(config.path()).unwrap()[0].suspend_after(),
        std::time::Duration::from_secs(12 * 60 * 60)
    );
}

#[test]
fn a_file_with_no_pool_is_written_as_it_was_before_pools() {
    let config = tempfile::tempdir().unwrap();
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let file = the_file(config.path());
    let mut keys: Vec<&str> = file
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["runners", "version"]);
    assert!(pools(config.path()).unwrap().is_empty());
}

#[test]
fn a_pools_row_whole_cpus_and_set_limits_read_back_as_written() {
    let config = tempfile::tempdir().unwrap();
    let set = Set {
        millicpus: Some(3000),
        memory_mib: Some(8192),
        processes: Some(2048),
        tmp_mib: Some(512),
        suspend_after: Some(std::time::Duration::from_secs(48 * 60 * 60)),
        frames: Some(30),
        width: Some(1920),
        chosen: crate::poollimits::Chosen::default()
            .with(crate::poollimits::LimitId::ProfileSize, Some(256)),
    };
    record_pool(config.path(), &pool("big", set)).unwrap();
    let row = &the_file(config.path())["pools"][0];
    assert_eq!(row["cpus"], 3);
    assert_eq!((&row["frames"], &row["width"]), (&30.into(), &1920.into()));
    assert_eq!(pools(config.path()).unwrap()[0].set(), set);
}

/// #3297: a pool's browser frame limits over the link are its own, and one that sets neither
/// keeps spec #2041's 15 a second and 1280 pixels.
#[test]
fn a_pools_browsers_are_watched_over_the_link_at_its_own_frames_or_the_defaults() {
    let image = || Image::pinned(IMAGE).unwrap();
    let plain = Pool::new("plain", image(), Set::default()).unwrap();
    assert_eq!(
        plain.link_frames(),
        LinkFrames {
            frames: 15,
            width: 1280
        }
    );
    let fast = Pool::new(
        "fast",
        image(),
        Set {
            frames: Some(60),
            width: Some(3840),
            ..Set::default()
        },
    )
    .unwrap();
    assert_eq!(
        fast.link_frames(),
        LinkFrames {
            frames: 60,
            width: 3840
        }
    );
    let slow = Pool::new(
        "slow",
        image(),
        Set {
            frames: Some(1),
            ..Set::default()
        },
    )
    .unwrap();
    assert_eq!(
        slow.link_frames(),
        LinkFrames {
            frames: 1,
            width: 1280
        }
    );
    for set in [
        Set {
            frames: Some(0),
            ..Set::default()
        },
        Set {
            frames: Some(61),
            ..Set::default()
        },
        Set {
            width: Some(319),
            ..Set::default()
        },
        Set {
            width: Some(3841),
            ..Set::default()
        },
    ] {
        assert!(Pool::new("builds", image(), set).is_err(), "{set:?}");
    }
    // Its definition, which a login's opt-in is bound to, changes with them.
    assert_ne!(
        plain.definition_digest(),
        Pool::new(
            "plain",
            image(),
            Set {
                width: Some(1920),
                ..Set::default()
            }
        )
        .unwrap()
        .definition_digest()
    );
}

#[test]
fn a_file_of_an_unknown_shape_is_refused_whole_and_never_replaced() {
    let config = tempfile::tempdir().unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let row = serde_json::json!({ "name": "builds", "kind": "docker", "image": IMAGE });
    let with = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut row = row.clone();
        change(&mut row);
        serde_json::json!({ "version": 1, "runners": [], "pools": [row] }).to_string()
    };
    for text in [
        serde_json::json!({ "version": 1, "runners": [], "extra": [] }).to_string(),
        serde_json::json!({ "version": 1, "pools": [] }).to_string(),
        serde_json::json!({ "version": 1, "runners": [], "pools": {} }).to_string(),
        serde_json::json!({ "version": 1, "runners": [], "pools": [row, row] }).to_string(),
        with(&|row| row["kind"] = "podman".into()),
        with(&|row| row["owned"] = true.into()),
        // Warming is never a key of a pool's row (#7866): an older purlis would refuse the file.
        with(&|row| row["warmOnOpen"] = false.into()),
        with(&|row| row["mintInCluster"] = true.into()),
        with(&|row| row["image"] = "ghcr.io/purlis/purlis-runner:latest".into()),
        with(&|row| row["name"] = "Builds".into()),
        with(&|row| row["cpus"] = "2".into()),
        with(&|row| row["cpus"] = 1.0005.into()),
        with(&|row| row["cpus"] = (-1).into()),
        with(&|row| row["memory"] = 100.into()),
        with(&|row| row["memory"] = 1.5.into()),
        with(&|row| row["processes"] = 8.into()),
        with(&|row| row["tmp"] = 999_999.into()),
        with(&|row| row["suspendAfter"] = 86_400.into()),
        with(&|row| row["suspendAfter"] = "1d".into()),
        with(&|row| row["suspendAfter"] = "1h30m".into()),
        with(&|row| row["suspendAfter"] = "30s".into()),
        with(&|row| row["suspendAfter"] = "721h".into()),
        with(&|row| row["suspendAfter"] = "suspendafter".into()),
        // A price is a decimal in a string and an ISO 4217 code, and nothing else (#3491).
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": 0.12, "currency": "EUR"})),
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": "-1", "currency": "EUR"})),
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": "1e3", "currency": "EUR"})),
        with(&|row| {
            row["pricePerHour"] = serde_json::json!({"amount": "0.1234567", "currency": "EUR"})
        }),
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": "012", "currency": "EUR"})),
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": "1.", "currency": "EUR"})),
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": "1", "currency": "eur"})),
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": "1", "currency": "EURO"})),
        with(&|row| row["pricePerHour"] = serde_json::json!({"amount": "1"})),
        with(&|row| {
            row["pricePerHour"] =
                serde_json::json!({"amount": "1", "currency": "EUR", "per": "hour"});
        }),
        with(&|row| row["pricePerHour"] = "1 EUR".into()),
        // A pool's profiles are a list of profile names, each once (#4047).
        with(&|row| row["profiles"] = "work".into()),
        with(&|row| row["profiles"] = serde_json::json!([1])),
        with(&|row| row["profiles"] = serde_json::json!(["Work Things"])),
        with(&|row| row["profiles"] = serde_json::json!(["work", "work"])),
        with(&|row| row["frames"] = 0.into()),
        with(&|row| row["frames"] = "15".into()),
        with(&|row| row["width"] = 70_000.into()),
        with(&|row| row["width"] = 100.into()),
        with(&|row| {
            row.as_object_mut().unwrap().remove("kind");
        }),
    ] {
        folder
            .replace_file(crate::machine::RUNNERS_FILE, text.as_bytes())
            .unwrap();
        assert!(pools(config.path()).is_err(), "{text} was read");
        assert!(read(config.path()).is_err(), "{text} was read");
        assert!(record_pool(config.path(), &pool("other", Set::default())).is_err());
        let there =
            std::fs::read_to_string(folder.path().join(crate::machine::RUNNERS_FILE)).unwrap();
        assert_eq!(there, text, "the file was replaced");
    }
}

#[test]
fn a_pool_is_not_recorded_under_a_name_a_pool_or_a_runner_holds() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    for taken in ["builds", "first"] {
        assert!(
            record_pool(config.path(), &pool(taken, Set::default())).is_err(),
            "{taken}"
        );
    }
    assert_eq!(pools(config.path()).unwrap().len(), 1);
}

#[test]
fn a_pool_name_is_a_runner_name() {
    for usable in ["builds", "a", "pool-2", &"a".repeat(40)] {
        assert_eq!(usable_pool_name(usable), Ok(()), "{usable}");
    }
    for refused in [
        "",
        "-a",
        "a-",
        "Builds",
        "a b",
        "a_b",
        "a/b",
        &"a".repeat(41),
    ] {
        assert!(usable_pool_name(refused).is_err(), "{refused:?} was taken");
        assert!(
            Pool::new(refused, Image::pinned(IMAGE).unwrap(), Set::default()).is_err(),
            "{refused:?} was taken"
        );
    }
}

#[test]
fn a_pools_limits_are_held_to_what_a_runner_needs() {
    let image = || Image::pinned(IMAGE).unwrap();
    for set in [
        Set {
            memory_mib: Some(256),
            ..Set::default()
        },
        Set {
            processes: Some(10),
            ..Set::default()
        },
        Set {
            millicpus: Some(1),
            ..Set::default()
        },
        // A /tmp larger than the default memory it counts against.
        Set {
            tmp_mib: Some(8192),
            ..Set::default()
        },
        // Suspended before a link that drops can come back, or never in practice.
        Set {
            suspend_after: Some(std::time::Duration::from_secs(59)),
            ..Set::default()
        },
        Set {
            suspend_after: Some(std::time::Duration::from_secs(31 * 24 * 60 * 60)),
            ..Set::default()
        },
    ] {
        assert!(Pool::new("builds", image(), set).is_err(), "{set:?}");
    }
}

#[test]
fn a_workspace_reaches_only_a_runner_whose_pool_and_runner_are_both_kept() {
    let config = tempfile::tempdir().unwrap();
    // Nothing kept: no pool.
    assert!(runner_for(config.path(), "first").is_err());
    // A runner kept with no pool of its name is not a pool's runner.
    let kept = keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let refused = runner_for(config.path(), "first").unwrap_err();
    assert!(
        refused.to_string().contains("not on this machine"),
        "{refused}"
    );
    // A pool whose runner is not kept starts nothing.
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    let refused = runner_for(config.path(), "builds").unwrap_err();
    assert!(refused.to_string().contains("has no runner"), "{refused}");
    // Both kept: its runner.
    forget(config.path(), "first").unwrap();
    forget_pool(config.path(), "builds").unwrap();
    // The runner is gone, so its name is free for a pool, which reaches it once it is kept as
    // the pool's runner.
    record_pool(config.path(), &pool("first", Set::default())).unwrap();
    let locked = lock(config.path());
    keep_for_its_pool(
        config.path(),
        "first",
        &made(),
        &kept.pinned,
        &OURS,
        &locked,
    )
    .unwrap();
    drop(locked);
    assert_eq!(
        runner_for(config.path(), "first").unwrap().pinned,
        kept.pinned
    );
}

#[test]
fn a_runner_is_not_kept_under_a_pools_name_but_as_the_pools_own() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("first", Set::default())).unwrap();
    let refused = keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap_err();
    assert!(
        refused.to_string().contains("named as pool first"),
        "{refused}"
    );
    assert!(read(config.path()).unwrap().is_empty());
}

#[test]
fn a_pools_runner_of_another_image_is_not_its_runner() {
    let config = tempfile::tempdir().unwrap();
    let other = Image::pinned(&format!("ghcr.io/team/runner@sha256:{}", "1".repeat(64))).unwrap();
    record_pool(
        config.path(),
        &Pool::new("first", other, Set::default()).unwrap(),
    )
    .unwrap();
    let locked = lock(config.path());
    keep_for_its_pool(
        config.path(),
        "first",
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
        &locked,
    )
    .unwrap();
    drop(locked);
    let refused = runner_for(config.path(), "first").unwrap_err();
    assert!(
        refused.to_string().contains("no runner of its image"),
        "{refused}"
    );
}

#[test]
fn a_runner_kept_of_a_pool_and_draining_reads_back_as_it_was_written() {
    let config = tempfile::tempdir().unwrap();
    let path = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let row = |name: &str, extra: serde_json::Value| {
        let mut row = serde_json::json!({
            "name": name,
            "pool": "docker",
            "container": "a".repeat(64),
            "image": IMAGE,
            "user": "10001:10001",
            "home": "/home/purlis",
            "device": format!("01JB0RUNNER000000000000000{}", name.len() % 10),
            "key": "12".repeat(32),
            "paired": 1,
        });
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        row
    };
    let text = serde_json::json!({
        "version": 1,
        "pools": [{ "name": "first", "kind": "docker", "image": IMAGE }],
        "runners": [
            row("first", serde_json::json!({ "draining": true })),
            row("first-01234567", serde_json::json!({ "of": "first" })),
        ],
    });
    write_private(&path, &text);

    let kept = read(config.path()).unwrap();
    assert!(kept[0].draining && kept[0].of.is_none());
    assert_eq!(kept[0].pool(), "first");
    assert_eq!(kept[1].of.as_deref(), Some("first"));
    assert!(!kept[1].draining);
    assert_eq!(
        runner_for(config.path(), "first").unwrap().name(),
        "first-01234567"
    );
    assert_eq!(draining(config.path()).unwrap().len(), 1);

    // Written back exactly: `of` and `draining` only where they say something.
    let locked = lock(config.path());
    forget_pool_locked(config.path(), "none", &locked).unwrap();
    let held = load(config.path()).unwrap();
    write(config.path(), &held).unwrap();
    assert_eq!(the_file(config.path())["runners"], text["runners"]);
}

#[test]
fn a_runner_row_with_a_draining_that_is_not_true_or_an_unusable_pool_is_refused() {
    for extra in [
        serde_json::json!({ "draining": false }),
        serde_json::json!({ "draining": "yes" }),
        serde_json::json!({ "of": "Not A Pool" }),
        serde_json::json!({ "of": 3 }),
        serde_json::json!({ "else": 1 }),
    ] {
        let config = tempfile::tempdir().unwrap();
        let path = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut row = serde_json::json!({
            "name": "first",
            "pool": "docker",
            "container": "a".repeat(64),
            "image": IMAGE,
            "user": "10001:10001",
            "home": "/home/purlis",
            "device": "01JB0RUNNER0000000000000000",
            "key": "12".repeat(32),
            "paired": 1,
        });
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        write_private(
            &path,
            &serde_json::json!({ "version": 1, "runners": [row] }),
        );
        assert!(read(config.path()).is_err(), "{extra}");
    }
}

fn write_private(path: &Path, text: &serde_json::Value) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, text.to_string()).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// A pool declares its price per hour in the file, and purlis keeps it as it was written
/// through every write (#3491): its amount the decimal it was, never a float.
#[test]
fn a_pools_price_per_hour_is_read_and_kept_as_it_was_declared() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    let mut text = the_file(config.path());
    text["pools"][0]["pricePerHour"] = serde_json::json!({"amount": "0.10", "currency": "EUR"});
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
        .unwrap()
        .replace_file(crate::machine::RUNNERS_FILE, text.to_string().as_bytes())
        .unwrap();
    let read = pools(config.path()).unwrap();
    let price = read[0].price().expect("a price");
    assert_eq!((price.amount(), price.currency()), ("0.10", "EUR"));
    // Another write of the file keeps it, as declared.
    record_pool(config.path(), &pool("tests", Set::default())).unwrap();
    assert_eq!(
        the_file(config.path())["pools"][0]["pricePerHour"],
        serde_json::json!({"amount": "0.10", "currency": "EUR"})
    );
    assert!(
        the_file(config.path())["pools"][1]
            .get("pricePerHour")
            .is_none(),
        "a pool that declares none is written with none"
    );
}

/// A price is not how a pool is defined: declaring one leaves its definition's digest, which
/// its logins are held to, as it was (#3491).
#[test]
fn a_pools_price_leaves_its_definition_digest_as_it_was() {
    let plain = pool("builds", Set::default());
    let priced = plain.clone().priced(Some(Price::new("3", "USD").unwrap()));
    assert_eq!(plain.definition_digest(), priced.definition_digest());
}

#[test]
fn a_price_is_a_plain_decimal_and_an_iso_4217_code() {
    for amount in ["0", "0.5", "12", "123456789.123456", "0.000001"] {
        assert!(Price::new(amount, "JPY").is_ok(), "{amount}");
    }
    for amount in [
        "",
        ".5",
        "1.",
        "01",
        "+1",
        "-1",
        "1e2",
        "1,5",
        "1234567890",
        "0.1234567",
    ] {
        assert!(Price::new(amount, "EUR").is_err(), "{amount}");
    }
    for currency in ["eur", "EU", "EURO", "E1R", ""] {
        assert!(Price::new("1", currency).is_err(), "{currency}");
    }
}

/// A price typed by hand that is not one refuses the whole file, as any other bad value does,
/// and says which pool's price it is and how to write it (#3491).
#[test]
fn a_bad_price_refuses_the_file_and_says_which_pool_and_how_to_write_it() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    for (price, said) in [
        (
            serde_json::json!({"amount": 0.40, "currency": "EUR"}),
            "the amount in a string",
        ),
        (
            serde_json::json!({"amount": "0,40", "currency": "EUR"}),
            "\"0,40\" is not a price per hour",
        ),
        (
            serde_json::json!({"amount": "0.40", "currency": "euro"}),
            "ISO 4217",
        ),
    ] {
        let mut text = the_file(config.path());
        text["pools"][0]["pricePerHour"] = price;
        folder
            .replace_file(crate::machine::RUNNERS_FILE, text.to_string().as_bytes())
            .unwrap();
        let why = pools(config.path()).unwrap_err().to_string();
        assert!(why.contains("the pricePerHour of pool builds"), "{why}");
        assert!(why.contains(said), "{why}");
        assert!(read(config.path()).is_err(), "the whole file is refused");
        // Put back as purlis writes it, for the next case.
        text["pools"][0]
            .as_object_mut()
            .unwrap()
            .remove("pricePerHour");
        folder
            .replace_file(crate::machine::RUNNERS_FILE, text.to_string().as_bytes())
            .unwrap();
    }
}

#[test]
fn a_cluster_pools_row_of_another_shape_refuses_the_file_whole_and_never_replaces_it() {
    let config = tempfile::tempdir().unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let key = format!("ed25519:{}", "ab".repeat(32));
    let pool_row = serde_json::json!({
        "name": "team", "kind": "cluster", "kubeconfig": "/home/ada/.kube/config",
        "context": "team", "pool": "default", "namespace": "ada", "operatorKey": key,
        "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
        "holds": ["/opt/homebrew/bin/kubectl"],
    });
    let runner_row = serde_json::json!({
        "name": "team", "pool": "cluster", "namespace": "ada", "claim": "team-1",
        "claimUid": "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60", "requester": "ada@example.com",
        "pod": "team-1", "device": "01JB0RUNNER0000000000000000", "key": "4d".repeat(32),
        "paired": 1_800_000_000_u64,
    });
    let file = |pool: &serde_json::Value, runner: &serde_json::Value| {
        serde_json::json!({ "version": 1, "runners": [runner], "pools": [pool] }).to_string()
    };
    // As purlis writes it, it is read.
    folder
        .replace_file(
            crate::machine::RUNNERS_FILE,
            file(&pool_row, &runner_row).as_bytes(),
        )
        .unwrap();
    let (cluster, kept) = cluster_runner_for(config.path(), "team").unwrap().unwrap();
    assert_eq!(cluster.operator().spelled(), key);
    // A pool kept with its key alone, before its cluster was pinned (#3305), is read, and
    // reaches no runner: it is to be added again.
    let mut keyed_alone = pool_row.clone();
    keyed_alone.as_object_mut().unwrap().remove("cluster");
    folder
        .replace_file(
            crate::machine::RUNNERS_FILE,
            file(&keyed_alone, &runner_row).as_bytes(),
        )
        .unwrap();
    assert_eq!(cluster_pools(config.path()).unwrap().len(), 1);
    let refused = cluster_runner_for(config.path(), "team").unwrap_err();
    assert!(refused.to_string().contains("add it again"), "{refused}");
    assert_eq!(kept.pod, "team-1");
    let pool_with = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut row = pool_row.clone();
        change(&mut row);
        file(&row, &runner_row)
    };
    let runner_with = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut row = runner_row.clone();
        change(&mut row);
        file(&pool_row, &row)
    };
    // How its key was confirmed (#4495) is read with it, as either word, and absent is none.
    for (word, confirmed) in [
        ("pasted", clusterpool::Confirmed::Pasted),
        ("made-here", clusterpool::Confirmed::MadeHere),
    ] {
        folder
            .replace_file(
                crate::machine::RUNNERS_FILE,
                pool_with(&|row| row["keyConfirmed"] = word.into()).as_bytes(),
            )
            .unwrap();
        let pool = cluster_pools(config.path()).unwrap().remove(0);
        assert_eq!(pool.confirmed(), Some(confirmed));
        assert_eq!(cluster_pool_to_row(&pool)["keyConfirmed"], word);
    }
    for text in [
        pool_with(&|row| row["keyConfirmed"] = "shown".into()),
        pool_with(&|row| row["keyConfirmed"] = true.into()),
        pool_with(&|row| row["kubeconfig"] = "kube/config".into()),
        pool_with(&|row| row["context"] = "--server=evil".into()),
        pool_with(&|row| row["pool"] = "Default".into()),
        pool_with(&|row| row["namespace"] = "a.b".into()),
        pool_with(&|row| row["operatorKey"] = "ab".repeat(32).into()),
        pool_with(&|row| row["cluster"] = "kube-system".into()),
        pool_with(&|row| row["holds"] = serde_json::json!(["kubectl"])),
        pool_with(&|row| {
            row.as_object_mut().unwrap().remove("holds");
        }),
        pool_with(&|row| row["image"] = IMAGE.into()),
        pool_with(&|row| {
            row.as_object_mut().unwrap().remove("operatorKey");
        }),
        runner_with(&|row| row["name"] = "other".into()),
        runner_with(&|row| row["pod"] = "pod/team-1".into()),
        runner_with(&|row| row["claimUid"] = "1".into()),
        runner_with(&|row| row["container"] = ID.into()),
        runner_with(&|row| {
            row.as_object_mut().unwrap().remove("requester");
        }),
    ] {
        folder
            .replace_file(crate::machine::RUNNERS_FILE, text.as_bytes())
            .unwrap();
        assert!(pools(config.path()).is_err(), "{text} was read");
        assert!(cluster_pools(config.path()).is_err(), "{text} was read");
        assert!(record_pool(config.path(), &pool("other", Set::default())).is_err());
        let there =
            std::fs::read_to_string(folder.path().join(crate::machine::RUNNERS_FILE)).unwrap();
        assert_eq!(there, text, "the file was replaced");
    }
}

#[test]
fn every_cluster_pools_programs_are_listed_once() {
    let config = tempfile::tempdir().unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let row = |name: &str, holds: serde_json::Value| {
        serde_json::json!({
            "name": name, "kind": "cluster", "kubeconfig": "/home/ada/.kube/config",
            "context": "team", "pool": "default", "namespace": "ada",
            "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
            "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b", "holds": holds,
        })
    };
    let file = serde_json::json!({ "version": 1, "runners": [], "pools": [
        row("team", serde_json::json!(["/opt/homebrew/bin/kubectl", "/opt/homebrew/bin/gke-gcloud-auth-plugin"])),
        row("lab", serde_json::json!(["/opt/homebrew/bin/kubectl"])),
    ]});
    folder
        .replace_file(crate::machine::RUNNERS_FILE, file.to_string().as_bytes())
        .unwrap();
    assert_eq!(
        cluster_holds(config.path()),
        [
            std::path::PathBuf::from("/opt/homebrew/bin/kubectl"),
            std::path::PathBuf::from("/opt/homebrew/bin/gke-gcloud-auth-plugin"),
        ]
    );
}

/// **A pool keeps the profiles chosen for it** (#4047, `profiles`, ruled 2026-10-30): read and
/// written as they were chosen, in their order; a pool that names none is written with none.
#[test]
fn a_pools_profiles_are_read_and_kept_as_they_were_chosen() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    record_pool(config.path(), &pool("tests", Set::default())).unwrap();

    set_pool_profiles(
        config.path(),
        "builds",
        Some(vec!["work".to_owned(), "claude".to_owned()]),
    )
    .unwrap();

    assert_eq!(
        the_file(config.path())["pools"][0]["profiles"],
        serde_json::json!(["work", "claude"])
    );
    assert!(
        the_file(config.path())["pools"][1]
            .get("profiles")
            .is_none()
    );
    let read = pools(config.path()).unwrap();
    assert_eq!(
        read[0].profiles(),
        Some(&["work".to_owned(), "claude".to_owned()][..])
    );
    assert_eq!(read[1].profiles(), None);
    // Set back to none, the key goes.
    set_pool_profiles(config.path(), "builds", None).unwrap();
    assert!(
        the_file(config.path())["pools"][0]
            .get("profiles")
            .is_none()
    );
}

/// A pool that names its profiles keeps exactly those; one that names none keeps the profile a
/// new chat in the open project gets, and with no such profile, none (#4047).
#[test]
fn a_pool_keeps_its_named_profiles_or_else_the_projects_default() {
    let plain = pool("builds", Set::default());
    assert_eq!(plain.profiles_kept(Some("work")), vec!["work".to_owned()]);
    assert_eq!(plain.profiles_kept(None), Vec::<String>::new());
    let named = plain.keeping_profiles(Some(vec!["home".to_owned()]));
    assert_eq!(named.profiles_kept(Some("work")), vec!["home".to_owned()]);
    let none = pool("builds", Set::default()).keeping_profiles(Some(Vec::new()));
    assert_eq!(none.profiles_kept(Some("work")), Vec::<String>::new());
}

/// **Adding and removing a profile change the pool's record** (#4047): the first change of a
/// pool that named none starts from the project's default, so adding another keeps it and
/// removing it leaves an empty list, never the default again.
#[test]
fn adding_and_removing_a_profile_start_from_the_default_and_change_the_record() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    let named = |config: &Path| pools(config).unwrap()[0].profiles().map(<[String]>::to_vec);

    add_pool_profile(config.path(), "builds", "home", Some("work")).unwrap();
    assert_eq!(
        named(config.path()),
        Some(vec!["work".to_owned(), "home".to_owned()])
    );
    add_pool_profile(config.path(), "builds", "home", Some("work")).unwrap();
    assert_eq!(named(config.path()).unwrap().len(), 2, "kept once");

    remove_pool_profile(config.path(), "builds", "work", Some("work")).unwrap();
    remove_pool_profile(config.path(), "builds", "home", Some("work")).unwrap();
    assert_eq!(named(config.path()), Some(Vec::new()));
    assert_eq!(
        pools(config.path()).unwrap()[0].profiles_kept(Some("work")),
        Vec::<String>::new()
    );

    let refused = add_pool_profile(config.path(), "nowhere", "home", None).unwrap_err();
    assert!(
        refused.to_string().contains("no pool named nowhere"),
        "{refused}"
    );
    let refused = add_pool_profile(config.path(), "builds", "Not A Name", None).unwrap_err();
    assert!(
        refused.to_string().contains("not a profile's name"),
        "{refused}"
    );
}

/// **A pool that names none is given its profiles once** (#4060); one that names its own
/// keeps them as they are.
#[test]
fn a_pool_that_names_none_is_given_its_profiles_and_one_that_names_its_own_keeps_them() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    let named = |config: &Path| pools(config).unwrap()[0].profiles().map(<[String]>::to_vec);

    name_pool_profiles_where_none(config.path(), "builds", vec!["work".to_owned()]).unwrap();
    assert_eq!(named(config.path()), Some(vec!["work".to_owned()]));

    name_pool_profiles_where_none(config.path(), "builds", vec!["home".to_owned()]).unwrap();
    assert_eq!(named(config.path()), Some(vec!["work".to_owned()]));
}

/// The profiles a pool keeps are not how it is defined: choosing them leaves its definition's
/// digest as it was, as a price does.
#[test]
fn a_pools_profiles_leave_its_definition_digest_as_it_was() {
    let plain = pool("builds", Set::default());
    let named = plain
        .clone()
        .keeping_profiles(Some(vec!["work".to_owned()]));
    assert_eq!(plain.definition_digest(), named.definition_digest());
}

/// A cluster pool as purlis writes it, with its one runner, in `config`'s `runners.json`.
pub(crate) fn a_cluster_pool_in(config: &Path) {
    let folder = purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config)).unwrap();
    let file = serde_json::json!({
        "version": 1,
        "pools": [{
            "name": "team", "kind": "cluster", "kubeconfig": "/home/ada/.kube/config",
            "context": "team", "pool": "default", "namespace": "ada",
            "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
            "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
            "holds": ["/opt/homebrew/bin/kubectl"],
        }],
        "runners": [{
            "name": "team", "pool": "cluster", "namespace": "ada", "claim": "team-1",
            "claimUid": "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60", "requester": "ada@example.com",
            "pod": "team-1", "device": "01JB0RUNNER0000000000000000", "key": "4d".repeat(32),
            "paired": 1_800_000_000_u64,
        }],
    });
    folder
        .replace_file(crate::machine::RUNNERS_FILE, file.to_string().as_bytes())
        .unwrap();
}

/// **A cluster pool keeps the profiles chosen for it, as a Docker pool does** (#3819, `profiles`
/// in its record, ruled 2026-10-30): the same key, read and written the same way, changed by the
/// same adds and removes, and a list of another shape refuses the file.
#[test]
fn a_cluster_pools_profiles_are_kept_in_its_record_as_a_docker_pools_are() {
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool_in(config.path());
    assert_eq!(profiles_of(config.path(), "team").unwrap(), None);
    assert_eq!(
        profiles_kept_of(config.path(), "team", Some("work")).unwrap(),
        vec!["work".to_owned()]
    );

    add_pool_profile(config.path(), "team", "home", Some("work")).unwrap();
    assert_eq!(
        the_file(config.path())["pools"][0]["profiles"],
        serde_json::json!(["work", "home"])
    );
    assert_eq!(
        profiles_of(config.path(), "team").unwrap(),
        Some(vec!["work".to_owned(), "home".to_owned()])
    );
    // What else the row holds stays as it was: the runner is still reached.
    assert!(cluster_runner_for(config.path(), "team").unwrap().is_some());

    remove_pool_profile(config.path(), "team", "work", Some("work")).unwrap();
    assert_eq!(
        profiles_kept_of(config.path(), "team", Some("work")).unwrap(),
        vec!["home".to_owned()]
    );
    set_pool_profiles(config.path(), "team", None).unwrap();
    assert!(
        the_file(config.path())["pools"][0]
            .get("profiles")
            .is_none()
    );

    let refused = profiles_of(config.path(), "nowhere").unwrap_err();
    assert!(
        refused.to_string().contains("no pool named nowhere"),
        "{refused}"
    );

    // A list of another shape is no list, and the file is refused whole.
    let mut text = the_file(config.path());
    text["pools"][0]["profiles"] = serde_json::json!(["work", "work"]);
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
        .unwrap()
        .replace_file(crate::machine::RUNNERS_FILE, text.to_string().as_bytes())
        .unwrap();
    assert!(cluster_pools(config.path()).is_err());
}

/// **A pool's limit is the person's once set, follows purlis's default while unset, and changes
/// nothing about the pool's runner** (spec #4275, Q11, Q13), on either kind of pool's row.
#[test]
fn a_pools_limit_is_saved_marked_as_the_persons_and_makes_no_new_runner() {
    use crate::poollimits::LimitId::ProfileFiles;
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &Pool::new("builds", Image::pinned(IMAGE).unwrap(), Set::default()).unwrap(),
    )
    .unwrap();
    let before = pools(config.path()).unwrap()[0].definition_digest();
    let chosen = |config: &Path| chosen_limits_of(config, "builds").unwrap();
    assert_eq!(chosen(config.path()).get(ProfileFiles), None);
    assert_eq!(chosen(config.path()).in_force(ProfileFiles), 8192);

    set_pool_limit(config.path(), "builds", ProfileFiles, Some(11_264)).unwrap();

    assert_eq!(chosen(config.path()).get(ProfileFiles), Some(11_264));
    assert_eq!(
        pools(config.path()).unwrap()[0].definition_digest(),
        before,
        "it applies from the next attempt"
    );

    assert!(set_pool_limit(config.path(), "builds", ProfileFiles, Some(0)).is_err());
    assert!(set_pool_limit(config.path(), "none", ProfileFiles, Some(9000)).is_err());
    assert_eq!(chosen(config.path()).get(ProfileFiles), Some(11_264));

    set_pool_limit(config.path(), "builds", ProfileFiles, None).unwrap();
    assert_eq!(chosen(config.path()).get(ProfileFiles), None, "a reset");
}

/// **#4396**: a Docker pool's runner holds at most half its memory of a profile, so a size above
/// it is refused as it is set, a size kept from before holds to it, and raising Memory raises it.
#[test]
fn a_docker_pools_profile_size_is_held_to_half_its_memory() {
    use crate::poollimits::LimitId::{Memory, ProfileSize};
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &Pool::new("builds", Image::pinned(IMAGE).unwrap(), Set::default()).unwrap(),
    )
    .unwrap();
    let chosen = |config: &Path| chosen_limits_of(config, "builds").unwrap();
    set_pool_limit(config.path(), "builds", ProfileSize, Some(1000)).unwrap();
    set_pool_limit(config.path(), "builds", Memory, Some(1024)).unwrap();

    assert_eq!(chosen(config.path()).in_force(ProfileSize), 512);
    let refused = set_pool_limit(config.path(), "builds", ProfileSize, Some(600))
        .unwrap_err()
        .to_string();
    assert!(refused.contains("Raise Memory"), "{refused}");
    set_pool_limit(config.path(), "builds", ProfileSize, Some(512)).unwrap();

    set_pool_limit(config.path(), "builds", Memory, Some(4096)).unwrap();
    set_pool_limit(config.path(), "builds", ProfileSize, Some(1024)).unwrap();
    assert_eq!(chosen(config.path()).in_force(ProfileSize), 1024);
}

/// **#4287**: what the team set is kept with the pool, refuses a value above it in the command's
/// words, keeps the person's own value, and follows the Pool at each link.
#[test]
fn a_cluster_pool_holds_to_what_the_team_set_and_follows_its_pool() {
    use crate::poollimits::LimitId::SignInWait;
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool_in(config.path());
    let name = "team";
    let team = serde_json::json!({"signInWait": {"default": 10, "highest": 40}});
    keep_cluster_team_limits(config.path(), name, Some(&team)).unwrap();

    let chosen = |config: &Path| chosen_limits_of(config, name).unwrap();
    assert_eq!(
        chosen(config.path()).in_force(SignInWait),
        10,
        "kept in its row"
    );
    let refused = set_pool_limit(config.path(), name, SignInWait, Some(41))
        .unwrap_err()
        .to_string();
    assert!(refused.contains("team that defines this pool"), "{refused}");
    set_pool_limit(config.path(), name, SignInWait, Some(40)).unwrap();

    // The team lowers it: the person's value stays theirs, and holds to it.
    let lower = serde_json::json!({"signInWait": {"highest": 30}});
    keep_cluster_team_limits(config.path(), name, Some(&lower)).unwrap();
    assert_eq!(chosen(config.path()).get(SignInWait), Some(40));
    assert_eq!(chosen(config.path()).in_force(SignInWait), 30);

    // The team takes it away.
    keep_cluster_team_limits(config.path(), name, None).unwrap();
    assert_eq!(chosen(config.path()).in_force(SignInWait), 40);
    assert_eq!(chosen(config.path()).team_highest(SignInWait), None);
}

/// **Only a cluster pool waits to be vouched for** (spec #4275): a Docker pool refuses a value,
/// and keeps what it had.
#[test]
fn a_docker_pool_refuses_the_wait_only_a_cluster_pool_has() {
    use crate::poollimits::LimitId::{CodeSendTime, VouchWait};
    let dir = tempfile::tempdir().unwrap();
    let pool = pool("builds", Set::default());
    record_pool(dir.path(), &pool).unwrap();
    let refused = set_pool_limit(dir.path(), pool.name(), VouchWait, Some(10)).unwrap_err();
    assert!(refused.to_string().contains("cluster pool's"), "{refused}");
    assert_eq!(
        chosen_limits_of(dir.path(), pool.name())
            .unwrap()
            .get(VouchWait),
        None
    );
    set_pool_limit(dir.path(), pool.name(), CodeSendTime, Some(20)).unwrap();
    assert_eq!(
        chosen_limits_of(dir.path(), pool.name())
            .unwrap()
            .get(CodeSendTime),
        Some(20)
    );
}

/// The file edited by hand: the first pool's row gains `key: value`.
fn a_limit_typed_into_the_file(config: &Path, key: &str, value: &str) {
    let file = crate::machine::dir(config).join(crate::machine::RUNNERS_FILE);
    let edited = std::fs::read_to_string(&file).unwrap().replacen(
        "\"name\"",
        &format!("\"{key}\":{value},\"name\""),
        1,
    );
    std::fs::write(&file, edited).unwrap();
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
}

/// A hand-edited file is held to the same check as the command (Q15), and costs that limit alone
/// (#4381).
#[test]
fn a_docker_pools_row_holding_the_vouch_wait_refuses_that_limit_in_the_commands_words() {
    use crate::poollimits::LimitId::VouchWait;
    let dir = tempfile::tempdir().unwrap();
    record_pool(dir.path(), &pool("builds", Set::default())).unwrap();
    a_limit_typed_into_the_file(dir.path(), "vouchWait", "10");

    let held = limits_held_of(dir.path(), "builds").unwrap();
    assert_eq!(held.chosen.get(VouchWait), None);
    let by_the_command = set_pool_limit(dir.path(), "builds", VouchWait, Some(10))
        .unwrap_err()
        .to_string();
    assert_eq!(held.refused[0].why, by_the_command);

    // A reset is the way to put it right.
    set_pool_limit(dir.path(), "builds", VouchWait, None).unwrap();
    assert_eq!(
        limits_held_of(dir.path(), "builds").unwrap().refused,
        Vec::new()
    );
}

/// **#4381**: one bad value leaves every pool and runner on the machine listed; the value stays
/// in the file through other writes, and setting or resetting that limit replaces it.
#[test]
fn a_bad_limit_in_the_file_costs_that_limit_alone_and_stays_until_it_is_put_right() {
    use crate::poollimits::LimitId::{CodeSendTime, ProfileSize};
    let dir = tempfile::tempdir().unwrap();
    record_pool(dir.path(), &pool("builds", Set::default())).unwrap();
    record_pool(dir.path(), &pool("other", Set::default())).unwrap();
    a_limit_typed_into_the_file(dir.path(), "profileSize", "\"lots\"");

    assert_eq!(pools(dir.path()).unwrap().len(), 2, "every pool is listed");
    let refused = |config: &Path| limits_held_of(config, "builds").unwrap().refused;
    let name_of_the_bad = refused(dir.path())[0].limit;
    assert_eq!(name_of_the_bad, ProfileSize);

    // Another write keeps what was typed.
    set_pool_limit(dir.path(), "builds", CodeSendTime, Some(20)).unwrap();
    assert_eq!(refused(dir.path()).len(), 1);
    let file = crate::machine::dir(dir.path()).join(crate::machine::RUNNERS_FILE);
    assert!(std::fs::read_to_string(&file).unwrap().contains("lots"));

    // A reset puts it right.
    set_pool_limit(dir.path(), "builds", ProfileSize, None).unwrap();
    assert_eq!(refused(dir.path()), Vec::new());
    assert!(!std::fs::read_to_string(&file).unwrap().contains("lots"));
}

/// **A project reaches no limit, and a chat can't propose the file** (Q6, story 27): the real
/// file is no proposable path, wherever it sits. `a_pools_limits_at_the_command_line` drives a
/// project that names a limit; the sandbox's own tests hold the file denied to a chat.
#[test]
fn the_pools_file_cannot_be_proposed_from_a_project() {
    let project = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("builds", Set::default())).unwrap();
    let real = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    assert!(real.is_file());
    assert!(crate::proposed::proposable(project.path(), &real).is_err());
    let inside = project.path().join(crate::machine::RUNNERS_FILE);
    std::fs::write(&inside, "{}").unwrap();
    assert!(crate::proposed::proposable(project.path(), &inside).is_err());
}

/// **A sign-out waiting in a terminal holds the running runner from a later drain's carry**, and
/// signing in there again lets it carry.
#[test]
fn a_sign_out_in_progress_holds_the_running_runner_until_a_sign_in_there() {
    let config = tempfile::tempdir().unwrap();
    let kept = keep(
        config.path(),
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();

    hold_every_runner_from_carrying(config.path(), kept.pool(), "work").unwrap();
    assert_eq!(read(config.path()).unwrap()[0].signed_out, ["work"]);

    carries_again(config.path(), kept.pool(), "other").unwrap();
    assert_eq!(read(config.path()).unwrap()[0].signed_out, ["work"]);

    carries_again(config.path(), kept.pool(), "work").unwrap();
    assert!(read(config.path()).unwrap()[0].signed_out.is_empty());
}

/// **A profile to sign in again is named until it is signed in or out there** (#10174), and is
/// read back from the file.
#[test]
fn a_profile_to_sign_in_again_is_named_until_it_is_signed_in_or_out() {
    let config = tempfile::tempdir().unwrap();
    let runner = answered("01JB0RUNNER0000000000000000");
    let kept = keep(config.path(), &made(), &runner, &OURS).unwrap();
    let to_sign_in = |names: &[&str]| {
        let locked = lock(config.path());
        let names: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
        note_locked(
            config.path(),
            kept.name(),
            |row| row.sign_in_again = names,
            &locked,
        )
        .unwrap();
    };
    let left = || read(config.path()).unwrap()[0].sign_in_again.clone();

    to_sign_in(&["work", "spare"]);
    assert_eq!(left(), ["work", "spare"]);
    carries_again(config.path(), kept.pool(), "work").unwrap();
    assert_eq!(left(), ["spare"], "signed in there");
    hold_every_runner_from_carrying(config.path(), kept.pool(), "spare").unwrap();
    assert!(left().is_empty(), "signed out there");

    to_sign_in(&["work"]);
    hold_from_carrying(config.path(), kept.pool(), "work").unwrap();
    assert!(left().is_empty(), "signed out of the pool");

    to_sign_in(&["work"]);
    no_sign_in_wanted(config.path(), kept.pool(), "spare").unwrap();
    assert_eq!(left(), ["work"], "another profile's answer");
    no_sign_in_wanted(config.path(), kept.pool(), "work").unwrap();
    assert!(
        left().is_empty(),
        "the runner answered that it is signed in"
    );
}

/// #4281: the file has no key for a limit that can't change: one typed in changes nothing.
#[test]
fn a_fixed_limit_typed_into_the_file_is_read_as_no_limit() {
    for fixed in crate::poollimits::fixed() {
        let dir = tempfile::tempdir().unwrap();
        record_pool(dir.path(), &pool("builds", Set::default())).unwrap();
        a_limit_typed_into_the_file(dir.path(), fixed.key, "60");
        assert!(crate::poollimits::of_key(fixed.key).is_none());
        // Any key purlis doesn't write refuses the file, as it always has.
        assert!(
            limits_held_of(dir.path(), "builds").is_err(),
            "{}",
            fixed.key
        );
    }
}

/// PC-8, under the file's lock: another value since writes nothing.
#[test]
fn a_set_held_to_what_was_there_writes_nothing_where_it_changed() {
    use crate::poollimits::LimitId::SignInWait;
    let dir = tempfile::tempdir().unwrap();
    record_pool(dir.path(), &pool("builds", Set::default())).unwrap();
    assert!(set_pool_limit_if(dir.path(), "builds", SignInWait, Some(30), None, false).unwrap());
    assert!(!set_pool_limit_if(dir.path(), "builds", SignInWait, Some(60), None, false).unwrap());
    let chosen = chosen_limits_of(dir.path(), "builds").unwrap();
    assert_eq!(chosen.get(SignInWait), Some(30));

    // A bad value typed since, with the person's own value gone, is a change too.
    set_pool_limit(dir.path(), "builds", SignInWait, None).unwrap();
    a_limit_typed_into_the_file(dir.path(), "signInWait", "\"lots\"");
    assert!(!set_pool_limit_if(dir.path(), "builds", SignInWait, None, None, false).unwrap());
    assert!(set_pool_limit_if(dir.path(), "builds", SignInWait, None, None, true).unwrap());
}

/// **A fresh runner's row says where its work goes back to** (#4569), and one that does not, or a
/// pool's own runner that says so, is not as purlis writes it.
#[test]
fn a_fresh_runners_row_keeps_its_project_and_workspace_and_no_other_row_has_them() {
    let row = |extra: serde_json::Value| {
        let mut row = serde_json::json!({
            "name": "team", "pool": "cluster", "namespace": "ada", "claim": "team-abc",
            "claimUid": "0b2f1a54-4d7b-4a64-9c0e-2f3b6c0a1d11", "requester": "ada@example.com",
            "pod": "team-abc-0", "device": "01JB0RUNNER0000000000000000",
            "key": "11".repeat(32), "paired": 1,
        });
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        row
    };
    let fresh = row(serde_json::json!({
        "chat": "01CHAT", "plane": "01PROJECT", "workspace": "app",
    }));
    let kept = cluster_runner_from_row(&fresh).expect("a fresh runner's row");
    let of = kept.of.clone().expect("where its work goes");
    assert_eq!(of.plane, "01PROJECT");
    assert_eq!(of.workspace, "app");
    assert_eq!(cluster_runner_to_row(&kept), fresh);

    assert!(cluster_runner_from_row(&row(serde_json::json!({}))).is_some());
    for not in [
        serde_json::json!({ "chat": "01CHAT" }),
        serde_json::json!({ "chat": "01CHAT", "plane": "01PROJECT" }),
        serde_json::json!({ "plane": "01PROJECT", "workspace": "app" }),
        serde_json::json!({ "chat": "01CHAT", "plane": "", "workspace": "app" }),
        serde_json::json!({ "chat": "01CHAT", "plane": "01PROJECT", "workspace": "../up" }),
    ] {
        assert!(
            cluster_runner_from_row(&row(not.clone())).is_none(),
            "{not}"
        );
    }
}

/// **A fresh runner's row names the checkout its chat started from** (#4569, the person's ruling
/// of 2026-11-02): only that checkout's window lets it go; a row from before names none, and any
/// window of its project does.
#[test]
fn a_fresh_runners_row_names_its_checkout_and_only_that_checkouts_window_lets_it_go() {
    let row = |extra: serde_json::Value| {
        let mut row = serde_json::json!({
            "name": "team", "pool": "cluster", "namespace": "ada", "claim": "team-abc",
            "claimUid": "0b2f1a54-4d7b-4a64-9c0e-2f3b6c0a1d11", "requester": "ada@example.com",
            "pod": "team-abc-0", "device": "01JB0RUNNER0000000000000000",
            "key": "11".repeat(32), "paired": 1,
        });
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        row
    };
    let fresh = row(serde_json::json!({
        "chat": "01CHAT", "plane": "01PROJECT", "workspace": "app", "root": "/work/one",
    }));
    let kept = cluster_runner_from_row(&fresh).expect("a fresh runner's row");
    assert_eq!(cluster_runner_to_row(&kept), fresh);
    let of = kept.of.expect("where its work goes");
    assert!(of.is_of("01PROJECT", Path::new("/work/one")));
    assert!(
        !of.is_of("01PROJECT", Path::new("/work/two")),
        "another checkout's"
    );
    assert!(!of.is_of("01OTHER", Path::new("/work/one")));

    let older = FreshOf { root: None, ..*of };
    assert!(older.is_of("01PROJECT", Path::new("/work/two")));

    for not in [
        serde_json::json!({ "root": "/work/one" }),
        serde_json::json!({
            "chat": "01CHAT", "plane": "01PROJECT", "workspace": "app", "root": "relative",
        }),
        serde_json::json!({
            "chat": "01CHAT", "plane": "01PROJECT", "workspace": "app", "root": 7,
        }),
    ] {
        assert!(
            cluster_runner_from_row(&row(not.clone())).is_none(),
            "{not}"
        );
    }
}

const HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n";

fn remote() -> Remote {
    remote_on("build-box")
}

/// A pool's machine `host`, reached over SSH and pinned.
pub(crate) fn remote_on(host: &str) -> Remote {
    Remote {
        route: crate::sshroute::Route::parse(&format!("ssh://me@{host}/var/run/docker.sock"))
            .unwrap(),
        pin: crate::sshroute::Pin {
            host_key: crate::sshroute::HostKey::parse(HOST_KEY).unwrap(),
            engine: crate::sshroute::EnginePin::Docker("ABCD:EFGH:IJKL".to_owned()),
        },
    }
}

#[test]
fn a_pool_on_another_machine_is_kept_with_its_route_and_pin_in_the_ruled_keys() {
    let config = tempfile::tempdir().unwrap();
    let kept = pool("build-box", Set::default()).on(Some(remote()));
    record_pool(config.path(), &kept).unwrap();
    assert_eq!(
        the_file(config.path())["pools"],
        serde_json::json!([{
            "name": "build-box",
            "kind": "remote-docker",
            "route": "ssh://me@build-box/var/run/docker.sock",
            "pin": { "hostKey": HOST_KEY, "engine": "ABCD:EFGH:IJKL" },
            "image": IMAGE,
        }])
    );
    let read = pools(config.path()).unwrap();
    assert_eq!(read, vec![kept]);
    assert_eq!(read[0].remote(), Some(&remote()));
}

#[test]
fn a_pool_on_another_machine_without_a_whole_pin_or_a_socket_is_not_read() {
    let config = tempfile::tempdir().unwrap();
    let file = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    for row in [
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "ssh://me@box/var/run/docker.sock" }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "ssh://me@box/var/run/docker.sock", "pin": { "hostKey": HOST_KEY } }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "ssh://me@box", "pin": { "hostKey": HOST_KEY, "engine": "X" } }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "tcp://box:2375", "pin": { "hostKey": HOST_KEY, "engine": "X" } }),
        serde_json::json!({ "name": "b", "kind": "docker", "image": IMAGE,
            "route": "ssh://me@box/var/run/docker.sock",
            "pin": { "hostKey": HOST_KEY, "engine": "X" } }),
    ] {
        std::fs::write(
            &file,
            serde_json::json!({ "version": 1, "pools": [row], "runners": [] }).to_string(),
        )
        .unwrap();
        assert!(pools(config.path()).is_err(), "{row} was read");
    }
}

#[test]
fn where_a_pools_engine_is_is_part_of_what_defines_it() {
    let here = pool("b", Set::default());
    let there = pool("b", Set::default()).on(Some(remote()));
    assert_ne!(here.definition_digest(), there.definition_digest());
}

const CA: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn tls_remote(key: crate::tlsroute::KeyFrom) -> crate::tlsroute::Remote {
    crate::tlsroute::Remote {
        route: crate::tlsroute::Route::parse("tcp://build-box").unwrap(),
        files: crate::tlsroute::Files::new(
            "/home/me/.docker/ca.pem".into(),
            "/home/me/.docker/cert.pem".into(),
            key,
        )
        .unwrap(),
        pin: crate::tlsroute::Pin {
            ca: crate::tlsroute::Fingerprint::parse(CA).unwrap(),
            engine: "ABCD:EFGH:IJKL".to_owned(),
        },
    }
}

#[test]
fn a_pool_over_dockers_tls_api_is_kept_with_its_files_and_ca_pin_in_the_ruled_keys() {
    let config = tempfile::tempdir().unwrap();
    for (key, tls) in [
        (
            crate::tlsroute::KeyFrom::File("/home/me/.docker/key.pem".into()),
            serde_json::json!({
                "ca": "/home/me/.docker/ca.pem",
                "cert": "/home/me/.docker/cert.pem",
                "key": "/home/me/.docker/key.pem",
            }),
        ),
        (
            crate::tlsroute::KeyFrom::Vault {
                plane: "/home/me/plane".into(),
                vault: "docker-box".to_owned(),
                key: "TLS_KEY".to_owned(),
            },
            serde_json::json!({
                "ca": "/home/me/.docker/ca.pem",
                "cert": "/home/me/.docker/cert.pem",
                "keyIn": { "plane": "/home/me/plane", "vault": "docker-box", "key": "TLS_KEY" },
            }),
        ),
    ] {
        let _ = std::fs::remove_dir_all(crate::machine::dir(config.path()));
        let kept = pool("build-box", Set::default()).on_engine(Some(tls_remote(key).into()));
        record_pool(config.path(), &kept).unwrap();
        assert_eq!(
            the_file(config.path())["pools"],
            serde_json::json!([{
                "name": "build-box",
                "kind": "remote-docker",
                "route": "tcp://build-box:2376",
                "tls": tls,
                "pin": { "ca": CA, "engine": "ABCD:EFGH:IJKL" },
                "image": IMAGE,
            }])
        );
        let read = pools(config.path()).unwrap();
        assert_eq!(read, vec![kept]);
        assert!(read[0].on_another_machine());
        assert_eq!(read[0].remote(), None, "no SSH route is read into it");
    }
}

#[test]
fn a_tcp_row_without_its_files_its_ca_or_a_whole_pin_is_not_read() {
    let config = tempfile::tempdir().unwrap();
    let file = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let tls = serde_json::json!({ "ca": "/ca.pem", "cert": "/cert.pem", "key": "/key.pem" });
    for row in [
        // Plain tcp://: no files at all.
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "tcp://box:2375", "pin": { "ca": CA, "engine": "X" } }),
        // TLS that verifies no server.
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "tcp://box:2376", "tls": { "cert": "/cert.pem", "key": "/key.pem" },
            "pin": { "ca": CA, "engine": "X" } }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "tcp://box:2376", "tls": tls, "pin": { "ca": CA } }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "tcp://box:2376", "tls": tls,
            "pin": { "hostKey": HOST_KEY, "engine": "X" } }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "tcp://box:2376",
            "tls": { "ca": "ca.pem", "cert": "/cert.pem", "key": "/key.pem" },
            "pin": { "ca": CA, "engine": "X" } }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "tcp://box:2376",
            "tls": { "ca": "/ca.pem", "cert": "/cert.pem", "key": "/key.pem",
                     "keyIn": { "plane": "/p", "vault": "v", "key": "k" } },
            "pin": { "ca": CA, "engine": "X" } }),
        // An SSH route with TLS files is no row purlis writes.
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "ssh://me@box/var/run/docker.sock", "tls": tls,
            "pin": { "hostKey": HOST_KEY, "engine": "X" } }),
        serde_json::json!({ "name": "b", "kind": "docker", "image": IMAGE, "tls": tls }),
    ] {
        std::fs::write(
            &file,
            serde_json::json!({ "version": 1, "pools": [row], "runners": [] }).to_string(),
        )
        .unwrap();
        assert!(pools(config.path()).is_err(), "{row} was read");
    }
}

/// A pool whose route was read from a Docker context keeps its name beside the route (#6268),
/// over either route; a local pool or a bad name is no row purlis writes; and keeping the pool
/// as it is forgets the name alone.
#[test]
fn a_pool_read_from_a_docker_context_keeps_its_name_and_forgets_only_it_when_kept_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    let ssh = pool("build-box", Set::default())
        .on(Some(remote()))
        .from_docker_context(Some("build-box".to_owned()));
    let tls = pool("lab", Set::default())
        .on_engine(Some(
            tls_remote(crate::tlsroute::KeyFrom::File(
                "/home/me/.docker/key.pem".into(),
            ))
            .into(),
        ))
        .from_docker_context(Some("lab".to_owned()));
    record_pool(config.path(), &ssh).unwrap();
    record_pool(config.path(), &tls).unwrap();
    let file = the_file(config.path());
    assert_eq!(file["pools"][0]["dockerContext"], "build-box");
    assert_eq!(file["pools"][1]["dockerContext"], "lab");
    let read = pools(config.path()).unwrap();
    assert_eq!(read, vec![ssh.clone(), tls]);
    assert_eq!(read[0].docker_context(), Some("build-box"));
    // A context's name is no part of what the pool runs on.
    assert_eq!(
        ssh.definition_digest(),
        pool("build-box", Set::default())
            .on(Some(remote()))
            .definition_digest()
    );

    forget_docker_context(config.path(), "build-box").unwrap();
    let read = pools(config.path()).unwrap();
    assert_eq!(read[0].docker_context(), None);
    assert_eq!(read[0].remote(), Some(&remote()));
    assert_eq!(read[1].docker_context(), Some("lab"));
    assert!(forget_docker_context(config.path(), "no-such-pool").is_err());

    let file = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    for row in [
        serde_json::json!({ "name": "b", "kind": "docker", "image": IMAGE,
            "dockerContext": "box" }),
        serde_json::json!({ "name": "b", "kind": "remote-docker", "image": IMAGE,
            "route": "ssh://me@box/var/run/docker.sock",
            "pin": { "hostKey": HOST_KEY, "engine": "X" }, "dockerContext": "-bad name" }),
    ] {
        std::fs::write(
            &file,
            serde_json::json!({ "version": 1, "pools": [row], "runners": [] }).to_string(),
        )
        .unwrap();
        assert!(pools(config.path()).is_err(), "{row} was read");
    }
}

/// **Check and trust again keeps the new pin, and only it** (#6270, ADR 0123 §3): the route, the
/// files and everything else of the pool stay as they were.
#[test]
fn a_pool_pinned_again_keeps_only_its_new_pin() {
    let config = tempfile::tempdir().unwrap();
    let kept = pool("build-box", Set::default()).on(Some(remote()));
    record_pool(config.path(), &kept).unwrap();
    let mut again = remote();
    again.pin.engine = crate::sshroute::EnginePin::Docker("MNOP:QRST:UVWX".to_owned());
    pin_again(config.path(), "build-box", &again.clone().into()).unwrap();
    assert_eq!(
        pools(config.path()).unwrap(),
        vec![kept.clone().on(Some(again.clone()))]
    );
    // Over TLS, the same: only the CA and engine pinned.
    let tls = pool("over-tls", Set::default()).on_engine(Some(
        tls_remote(crate::tlsroute::KeyFrom::File("/k.pem".into())).into(),
    ));
    record_pool(config.path(), &tls).unwrap();
    let mut tls_again = tls_remote(crate::tlsroute::KeyFrom::File("/k.pem".into()));
    tls_again.pin.ca = crate::tlsroute::Fingerprint::of_der(b"another ca");
    pin_again(config.path(), "over-tls", &tls_again.clone().into()).unwrap();
    assert_eq!(
        pools(config.path()).unwrap()[1],
        tls.on_engine(Some(tls_again.into()))
    );
}

#[test]
fn a_pin_is_kept_again_only_for_the_same_route_of_a_pool_on_another_machine() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    record_pool(config.path(), &pool("here", Set::default())).unwrap();
    let elsewhere = Remote {
        route: crate::sshroute::Route::parse("ssh://me@other-box/var/run/docker.sock").unwrap(),
        ..remote()
    };
    let before = the_file(config.path());
    for (name, remote) in [
        ("build-box", elsewhere.into()),
        (
            "build-box",
            tls_remote(crate::tlsroute::KeyFrom::File("/k.pem".into())).into(),
        ),
        ("here", remote().into()),
        ("gone", remote().into()),
    ] {
        assert!(
            pin_again(config.path(), name, &remote).is_err(),
            "{name} pinned again"
        );
    }
    assert_eq!(the_file(config.path()), before, "nothing changed");
}

/// **The owned mark of a pool on another machine names the pin it was given for** (#6271, ADR
/// 0123 §5): `owned` in its row is that pin, written in the pin's own shape, and taking the mark
/// back leaves the key out.
#[test]
fn a_pool_on_another_machine_marked_owned_keeps_the_pin_it_was_marked_for() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    assert!(
        !pools(config.path()).unwrap()[0].owned(),
        "not marked by default"
    );
    set_remote_owned(config.path(), "build-box", true, &remote().pin.to_json()).unwrap();
    let row = &the_file(config.path())["pools"][0];
    assert_eq!(row["owned"], row["pin"]);
    assert!(pools(config.path()).unwrap()[0].owned());
    set_remote_owned(config.path(), "build-box", false, &remote().pin.to_json()).unwrap();
    assert!(the_file(config.path())["pools"][0].get("owned").is_none());
    assert!(!pools(config.path()).unwrap()[0].owned());
}

/// **The mark is given only for the pin the person was shown** (#6271, ADR 0123 §5): an answer
/// given for a pin that is no longer the one on disk (trusted again meanwhile, in another window
/// or by a run) is refused, and nothing is written. Taking the mark back needs no pin.
#[test]
fn a_pool_on_another_machine_is_marked_only_for_the_pin_the_person_was_shown() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    let before = the_file(config.path());
    let mut other = remote();
    other.pin.engine = crate::sshroute::EnginePin::Docker("MNOP:QRST:UVWX".to_owned());
    let refused = set_remote_owned(config.path(), "build-box", true, &other.pin.to_json())
        .expect_err("another pin than the one on disk");
    assert!(refused.to_string().contains("trusted again"), "{refused}");
    assert_eq!(the_file(config.path()), before, "nothing written");
    set_remote_owned(config.path(), "build-box", true, &remote().pin.to_json()).unwrap();
    set_remote_owned(config.path(), "build-box", false, &other.pin.to_json()).unwrap();
    assert!(!pools(config.path()).unwrap()[0].owned());
}

/// **A TLS pin has one shape wherever it is written** (#6271): the row's pin, its mark and the
/// pin an answer names are all [`crate::tlsroute::Pin::to_json`].
#[test]
fn a_tls_pin_is_written_in_one_shape_on_the_row_and_in_its_mark() {
    let config = tempfile::tempdir().unwrap();
    let remote = tls_remote(crate::tlsroute::KeyFrom::File("/k.pem".into()));
    record_pool(
        config.path(),
        &pool("over-tls", Set::default()).on_engine(Some(remote.clone().into())),
    )
    .unwrap();
    assert_eq!(
        remote.pin.to_json(),
        serde_json::json!({ "ca": CA, "engine": "ABCD:EFGH:IJKL" })
    );
    assert_eq!(
        the_file(config.path())["pools"][0]["pin"],
        remote.pin.to_json()
    );
    assert_eq!(
        RemoteEngine::from(remote.clone()).pin_json(),
        remote.pin.to_json()
    );
}

/// Over Docker's TLS API, the same: the mark is the CA and engine pinned.
#[test]
fn a_pool_over_tls_marked_owned_keeps_the_ca_and_engine_it_was_marked_for() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("over-tls", Set::default()).on_engine(Some(
            tls_remote(crate::tlsroute::KeyFrom::File("/k.pem".into())).into(),
        )),
    )
    .unwrap();
    set_remote_owned(
        config.path(),
        "over-tls",
        true,
        &tls_remote(crate::tlsroute::KeyFrom::File("/k.pem".into()))
            .pin
            .to_json(),
    )
    .unwrap();
    let row = &the_file(config.path())["pools"][0];
    assert_eq!(row["owned"], row["pin"]);
    assert!(pools(config.path()).unwrap()[0].owned());
}

/// **A pin kept again clears the mark** (#6271, ADR 0123 §3): the person marks the machine again
/// if they still mean it. The same pin trusted again changes nothing.
#[test]
fn a_pool_pinned_again_to_another_pin_is_no_longer_marked_owned() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    set_remote_owned(config.path(), "build-box", true, &remote().pin.to_json()).unwrap();
    pin_again(config.path(), "build-box", &remote().into()).unwrap();
    assert!(pools(config.path()).unwrap()[0].owned(), "the same pin");
    let mut again = remote();
    again.pin.engine = crate::sshroute::EnginePin::Docker("MNOP:QRST:UVWX".to_owned());
    pin_again(config.path(), "build-box", &again.into()).unwrap();
    assert!(!pools(config.path()).unwrap()[0].owned());
    assert!(the_file(config.path())["pools"][0].get("owned").is_none());
}

/// A mark that names another pin than the pool's is no mark, and one of any other shape is not
/// as purlis writes it.
#[test]
fn an_owned_mark_naming_another_pin_is_not_a_mark_and_one_of_another_shape_is_refused() {
    let config = tempfile::tempdir().unwrap();
    // Written by purlis first, so the file is this user's alone as purlis keeps it.
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    let file = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    let with = |owned: serde_json::Value| {
        let row = serde_json::json!({
            "name": "build-box", "kind": "remote-docker", "image": IMAGE,
            "route": "ssh://me@build-box/var/run/docker.sock",
            "pin": { "hostKey": HOST_KEY, "engine": "ABCD:EFGH:IJKL" },
            "owned": owned,
        });
        std::fs::write(
            &file,
            serde_json::json!({ "version": 1, "pools": [row], "runners": [] }).to_string(),
        )
        .unwrap();
    };
    with(serde_json::json!({ "hostKey": HOST_KEY, "engine": "ABCD:EFGH:IJKL" }));
    assert!(pools(config.path()).unwrap()[0].owned(), "the pin it names");
    with(serde_json::json!({ "hostKey": HOST_KEY, "engine": "ANOTHER:ENGINE" }));
    assert!(!pools(config.path()).unwrap()[0].owned());
    with(serde_json::json!(true));
    assert!(pools(config.path()).is_err());
}

/// The mark is not how the pool is defined: marking it changes no digest an opt-in is bound to.
#[test]
fn the_owned_mark_of_a_pool_on_another_machine_is_not_in_its_definition() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    let before = pools(config.path()).unwrap()[0].definition_digest();
    set_remote_owned(config.path(), "build-box", true, &remote().pin.to_json()).unwrap();
    assert_eq!(pools(config.path()).unwrap()[0].definition_digest(), before);
}

/// A pool on this machine's own engine needs no mark, and has none to set.
#[test]
fn only_a_pool_on_another_machine_is_marked_owned() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("here", Set::default())).unwrap();
    let before = the_file(config.path());
    assert!(set_remote_owned(config.path(), "here", true, &remote().pin.to_json()).is_err());
    assert!(set_remote_owned(config.path(), "nowhere", true, &remote().pin.to_json()).is_err());
    assert_eq!(the_file(config.path()), before);
}

/// **A pool on another machine warms when a workspace that uses it opens, unless the person
/// turned it off** (#7866, #7186 Q5): on by default and left out of its row, so a build before it
/// **A pool warms on open by default, and turning it off leaves `runners.json` as it was**
/// (#7866): every key of that file is one an older purlis must know, and it refuses the whole file
/// on one it does not, so the pools turned off are named in a file of their own beside it, which
/// an older purlis never reads. Turned on again, and with the pool forgotten, its name goes.
/// Seen red: with `"warmOnOpen": false` on the pool's row, `runners.json` changed.
#[test]
fn a_pool_warms_on_open_by_default_and_off_leaves_runners_json_as_an_older_purlis_reads_it() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    let on = the_file(config.path());
    assert!(pools(config.path()).unwrap()[0].warms_on_open());
    let digest = pools(config.path()).unwrap()[0].definition_digest();
    let not_warmed = crate::machine::dir(config.path()).join(NOT_WARMED_FILE);
    assert!(
        !not_warmed.exists(),
        "nothing is written while every pool warms"
    );

    set_pool_warms_on_open(config.path(), "build-box", false).unwrap();
    assert_eq!(
        the_file(config.path()),
        on,
        "runners.json is as an older purlis reads it"
    );
    assert!(!pools(config.path()).unwrap()[0].warms_on_open());
    let named: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&not_warmed).unwrap()).unwrap();
    assert_eq!(
        named,
        serde_json::json!({"version": 1, "pools": ["build-box"]})
    );
    assert_eq!(
        pools(config.path()).unwrap()[0].definition_digest(),
        digest,
        "warming is not how the pool is defined: its runner is not made again"
    );

    set_pool_warms_on_open(config.path(), "build-box", true).unwrap();
    assert!(pools(config.path()).unwrap()[0].warms_on_open());
    assert!(!not_warmed.exists(), "on again, it is named nowhere");

    set_pool_warms_on_open(config.path(), "build-box", false).unwrap();
    forget_pool(config.path(), "build-box").unwrap();
    assert!(
        !not_warmed.exists(),
        "a pool added again under the name warms, as a new one does"
    );
}

/// **A list of the pools not warmed that cannot be read warms none** (#7866): the person turned
/// warming off for some pool, and which is not known, so no machine is reached until a chat
/// needs it; the pools themselves are read as ever.
#[test]
fn a_list_of_pools_not_warmed_that_cannot_be_read_warms_none() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default()).on(Some(remote())),
    )
    .unwrap();
    std::fs::write(
        crate::machine::dir(config.path()).join(NOT_WARMED_FILE),
        "not json",
    )
    .unwrap();
    let read = pools(config.path()).unwrap();
    assert_eq!(read.len(), 1);
    assert!(!read[0].warms_on_open());
}

/// **Only a pool reached over SSH warms** (#7866): a pool on this machine has no forward to open,
/// and a pool named by nothing kept is refused, with the file as it was.
#[test]
fn only_a_pool_reached_over_ssh_warms_on_open() {
    let config = tempfile::tempdir().unwrap();
    record_pool(config.path(), &pool("here", Set::default())).unwrap();
    let before = the_file(config.path());
    assert!(!pools(config.path()).unwrap()[0].warms_on_open());
    assert!(set_pool_warms_on_open(config.path(), "here", false).is_err());
    assert!(set_pool_warms_on_open(config.path(), "nowhere", false).is_err());
    assert_eq!(the_file(config.path()), before);
}

/// A pool made as the person answered on Connect is written marked, for the pin it is made with;
/// a pool on this machine's own engine takes no mark.
#[test]
fn a_pool_made_marked_is_written_with_the_pin_it_is_made_with() {
    let config = tempfile::tempdir().unwrap();
    record_pool(
        config.path(),
        &pool("build-box", Set::default())
            .on(Some(remote()))
            .marked(true),
    )
    .unwrap();
    let row = &the_file(config.path())["pools"][0];
    assert_eq!(row["owned"], row["pin"]);
    assert!(!pool("here", Set::default()).marked(true).owned());
}

/// **A runner's desktop tag and its home volume's name are kept with it** (#7192): the names
/// an adopted runner's container and volume have are read back as they were kept, and a runner
/// made before them is read back under the names it was made with.
#[test]
fn a_runners_names_are_read_back_as_they_were_kept() {
    let config = tempfile::tempdir().unwrap();
    let adopted = Made {
        runner: made().runner.adopted_by(OURS.device.as_str()),
        ..made()
    };
    keep(
        config.path(),
        &adopted,
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
    )
    .unwrap();
    let read = read(config.path()).unwrap();
    assert_eq!(read[0].made, adopted);
    assert_eq!(read[0].made.runner.volume(), "purlis-runner-first-home");
    assert_eq!(
        read[0].made.runner.container(),
        format!(
            "purlis-runner-first-{}",
            crate::dockerpool::device_tag(&OURS.device)
        )
    );
}

/// **A kept home volume's name is one Docker's own rule allows** (#7192): the name is handed to
/// `--mount type=volume,source=<name>`, where a `,` or `:` would add an option of its own, so a
/// row that holds one is unreadable, as a tag that is not 8 hex digits is.
#[test]
fn a_row_whose_home_volume_is_not_a_docker_volume_name_is_unreadable() {
    for bad in [
        "purlis-runner-first-home,source=/etc",
        "purlis-runner-first:home",
        "purlis-runner-first home",
        "purlis-runner-first/../home",
        "purlis-runner-",
    ] {
        let config = tempfile::tempdir().unwrap();
        let adopted = Made {
            runner: made().runner.adopted_by(OURS.device.as_str()),
            ..made()
        };
        keep(
            config.path(),
            &adopted,
            &answered("01JB0RUNNER0000000000000000"),
            &OURS,
        )
        .unwrap();
        let file = crate::machine::dir(config.path()).join(RUNNERS_FILE);
        let mut kept: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(kept["runners"][0]["home_volume"].is_string(), "{kept}");
        kept["runners"][0]["home_volume"] = bad.into();
        std::fs::write(&file, kept.to_string()).unwrap();
        assert!(read(config.path()).is_err(), "{bad}");
    }
}

/// #8288: a chat on a pool uses the person's forge sign-in only where this desktop is paired
/// with the pool's runner: a pool with no runner kept, and a runner that answered this desktop
/// is out of its peers, keep its token connection.
#[test]
fn a_pools_runner_is_paired_only_while_this_desktop_is_one_of_its_peers() {
    let config = tempfile::tempdir().unwrap();
    assert!(!pool_runner_paired(config.path(), "first"), "no pool");
    record_pool(config.path(), &pool("first", Set::default())).unwrap();
    assert!(!pool_runner_paired(config.path(), "first"), "no runner");
    let locked = lock(config.path());
    let kept = keep_for_its_pool(
        config.path(),
        "first",
        &made(),
        &answered("01JB0RUNNER0000000000000000"),
        &OURS,
        &locked,
    )
    .unwrap();
    assert!(
        pool_runner_paired(config.path(), "first"),
        "kept and paired"
    );
    note_locked(
        config.path(),
        kept.name(),
        |kept| kept.unpaired = true,
        &locked,
    )
    .unwrap();
    drop(locked);
    assert!(
        !pool_runner_paired(config.path(), "first"),
        "out of its peers"
    );
}

/// #10265: the person sets a pool's price in its settings, changes it and takes it away, and
/// nothing else of the pool moves.
#[test]
fn a_pools_price_is_set_changed_and_taken_away_and_the_rest_of_it_stays() {
    let config = tempfile::tempdir().unwrap();
    let set = Set {
        memory_mib: Some(8192),
        frames: Some(30),
        ..Set::default()
    };
    record_pool(config.path(), &pool("builds", set)).unwrap();
    let digest = pools(config.path()).unwrap()[0].definition_digest();

    let price = |amount: &str| Some(Price::new(amount, "EUR").unwrap());
    for kept in [price("0.40"), price("1.5"), None] {
        set_pool_price(config.path(), "builds", kept.clone()).unwrap();
        let read = pools(config.path()).unwrap();
        assert_eq!(read[0].price(), kept.as_ref());
        assert_eq!(read[0].set(), set);
        assert_eq!(read[0].definition_digest(), digest);
    }
    assert!(
        set_pool_price(config.path(), "nowhere", price("1"))
            .unwrap_err()
            .to_string()
            .contains("no Docker pool named nowhere")
    );
}

/// #10265: how a pool's browsers are watched over its link is changed in its settings, each part
/// back to its default where none is given; one out of bounds changes nothing.
#[test]
fn a_pools_browser_frames_are_changed_or_reset_and_one_out_of_bounds_changes_nothing() {
    let config = tempfile::tempdir().unwrap();
    let set = Set {
        memory_mib: Some(8192),
        ..Set::default()
    };
    let priced = pool("builds", set).priced(Some(Price::new("3", "USD").unwrap()));
    record_pool(config.path(), &priced).unwrap();
    let kept = || {
        let read = pools(config.path()).unwrap().remove(0);
        assert_eq!(read.set().memory_mib, Some(8192));
        assert!(read.price().is_some());
        (read.set().frames, read.set().width)
    };

    set_pool_link_frames(config.path(), "builds", Some(30), Some(1920)).unwrap();
    assert_eq!(kept(), (Some(30), Some(1920)));
    assert!(set_pool_link_frames(config.path(), "builds", Some(61), None).is_err());
    assert!(set_pool_link_frames(config.path(), "builds", None, Some(319)).is_err());
    assert_eq!(kept(), (Some(30), Some(1920)));
    set_pool_link_frames(config.path(), "builds", None, Some(1920)).unwrap();
    assert_eq!(kept(), (None, Some(1920)));
    assert!(set_pool_link_frames(config.path(), "nowhere", None, None).is_err());
}

/// #10265: a pool on another machine is reached at another address, or by another route, from its
/// settings. What the person set stays; the Docker context its old address was read from goes
/// with it. A pool on this machine has no connection to change.
#[test]
fn a_pool_is_reached_elsewhere_and_forgets_only_its_old_docker_context() {
    let config = tempfile::tempdir().unwrap();
    let set = Set {
        memory_mib: Some(8192),
        ..Set::default()
    };
    let far = pool("build-box", set)
        .on_engine(Some(remote().into()))
        .marked(true)
        .from_docker_context(Some("lab".to_owned()));
    record_pool(config.path(), &far).unwrap();
    record_pool(config.path(), &pool("here", Set::default())).unwrap();
    let kept = || pools(config.path()).unwrap().remove(0);

    // The same machine: nothing said of it changes.
    reach_at(
        config.path(),
        "build-box",
        &remote().into(),
        &remote().into(),
    )
    .unwrap();
    assert!(kept().owned());
    assert_eq!(kept().docker_context(), Some("lab"));

    let mut moved = remote();
    moved.route =
        crate::sshroute::Route::parse("ssh://ci@another-box/var/run/docker.sock").unwrap();
    let moved_to = || RemoteEngine::from(moved.clone());
    reach_at(
        config.path(),
        "build-box",
        &remote().into(),
        &moved.clone().into(),
    )
    .unwrap();
    assert_eq!(kept().remote_engine(), Some(&moved_to()));
    assert_eq!(kept().docker_context(), None);
    assert_eq!(kept().set(), set);

    for name in ["here", "nowhere"] {
        assert!(reach_at(config.path(), name, &remote().into(), &remote().into()).is_err());
    }

    // Checked while it was reached another way than it is now: what was checked is not kept.
    let late = reach_at(
        config.path(),
        "build-box",
        &remote().into(),
        &remote().into(),
    );
    assert!(late.is_err(), "a change begun before this one won");
    assert_eq!(kept().remote_engine(), Some(&moved_to()));
}
