// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::dockerpool::tests::{FakeDocker, ID, inspected};

/// What the engine prints for the pool's runner as this desktop makes it, under its tag (#7192).
fn inspected_ours() -> serde_json::Value {
    let name = format!("first-{}", crate::dockerpool::device_tag(OURS));
    let mut inspect = inspected();
    inspect[0]["Name"] = format!("/purlis-runner-{name}").into();
    inspect[0]["Mounts"][0]["Name"] = format!("purlis-runner-{name}-home").into();
    inspect
}
use crate::runners::Set;
use crate::runners::tests::pool;
use purlis_session_protocol::hostlink::LinkKey;

#[cfg(unix)]
mod clearing;

const OURS: &str = "01JA0DESKT0P00000000000000";

fn desktop() -> Pinned {
    Pinned {
        device: OURS.into(),
        key: LinkKey::generate().unwrap().public(),
    }
}

fn runner_answers() -> Pinned {
    Pinned {
        device: "01JB0RUNNER0000000000000000".into(),
        key: LinkKey::generate().unwrap().public(),
    }
}

/// What the runner made beside a pool's after an update answers: a device id of its own.
fn successor_answers() -> Pinned {
    Pinned {
        device: "01JB0RUNNER0000000000000001".into(),
        key: LinkKey::generate().unwrap().public(),
    }
}

/// A Docker that makes a runner called `first` of the runner image, and pairs it as `answers`.
fn a_docker(answers: &Pinned) -> FakeDocker {
    let fake = FakeDocker::new(&inspected_ours());
    fake.set(
        "image",
        r#"[{"Config":{"User":"10001:10001","Env":["PATH=/usr/bin","HOME=/home/purlis"]}}]"#,
    );
    fake.set(
        "paired",
        &format!("{}\n", crate::runnerlink::to_line(answers)),
    );
    // Its runner is made under this desktop's tag (#7192).
    named_as(
        &fake,
        &format!("first-{}", crate::dockerpool::device_tag(OURS)),
    );
    fake
}

#[test]
fn adding_a_pool_makes_its_runner_held_to_its_limits_pairs_it_and_keeps_it() {
    let config = tempfile::tempdir().unwrap();
    let (answers, ours) = (runner_answers(), desktop());
    let fake = a_docker(&answers);
    let kept = add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &ours,
    )
    .unwrap();
    assert_eq!(kept.name(), "first");
    assert_eq!(kept.pinned, answers);
    assert_eq!(kept.made.container.as_str(), ID);
    assert_eq!(runners::read(config.path()).unwrap(), vec![kept]);
    assert_eq!(runners::pools(config.path()).unwrap().len(), 1);
    let log = fake.file("log");
    assert!(log.contains("--cpus 2 --memory 4096m"), "{log}");
    assert!(log.contains("--user 10001:10001"), "{log}");
    // The runner was paired with this desktop's own pin, through the bridge.
    assert!(
        log.contains(&format!(
            "exec -i --user 10001:10001 {ID} /usr/local/bin/purlis bridge --pair"
        )),
        "{log}"
    );
    assert_eq!(fake.file("input").trim(), crate::runnerlink::to_line(&ours));
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().pinned,
        answers
    );
}

#[test]
fn a_pool_whose_runner_does_not_pair_is_taken_back_whole() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("paired", "not a pin\n");
    let refused = add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &desktop(),
    )
    .unwrap_err();
    assert!(refused.to_string().contains("not a device id"), "{refused}");
    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rm --force --volumes {ID}")),
        "{log}"
    );
    assert!(
        log.contains("volume rm --force purlis-runner-first-19f34e7e-home"),
        "{log}"
    );
    assert!(runners::pools(config.path()).unwrap().is_empty());
    assert!(runners::read(config.path()).unwrap().is_empty());
}

#[test]
fn a_pool_whose_runner_answers_this_desktops_own_device_id_is_taken_back() {
    let config = tempfile::tempdir().unwrap();
    let mut answers = runner_answers();
    answers.device = OURS.into();
    let fake = a_docker(&answers);
    assert!(
        add(
            config.path(),
            &fake.docker(),
            &pool("first", Set::default()),
            &desktop(),
        )
        .is_err()
    );
    assert!(fake.file("log").contains("container rm --force"));
    assert!(runners::pools(config.path()).unwrap().is_empty());
    assert!(runners::read(config.path()).unwrap().is_empty());
}

#[test]
fn a_pool_whose_image_names_no_user_makes_nothing_and_is_forgotten() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set(
        "image",
        r#"[{"Config":{"User":"","Env":["HOME=/home/purlis"]}}]"#,
    );
    let refused = add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &desktop(),
    )
    .unwrap_err();
    assert!(refused.to_string().contains("USER"), "{refused}");
    assert!(!fake.file("log").contains("run "), "{}", fake.file("log"));
    assert!(runners::pools(config.path()).unwrap().is_empty());
}

#[test]
fn a_pool_named_as_one_kept_already_makes_nothing() {
    let config = tempfile::tempdir().unwrap();
    runners::record_pool(config.path(), &pool("first", Set::default())).unwrap();
    let fake = a_docker(&runner_answers());
    assert!(
        add(
            config.path(),
            &fake.docker(),
            &pool("first", Set::default()),
            &desktop(),
        )
        .is_err()
    );
    assert_eq!(fake.file("log"), "");
    // The pool that was there stays.
    assert_eq!(runners::pools(config.path()).unwrap().len(), 1);
}

#[test]
fn removing_a_pool_removes_its_runner_whole_and_then_the_pool() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &desktop(),
    )
    .unwrap();
    let unpaired = std::cell::Cell::new(false);
    let unpair = |_: &runners::Kept| {
        unpaired.set(true);
        Ok(())
    };
    let removed = remove(config.path(), &fake.docker(), "first", Some(&unpair))
        .unwrap()
        .expect("its runner was removed");
    assert!(removed.forgotten && unpaired.get());
    assert!(runners::pools(config.path()).unwrap().is_empty());
    assert!(runners::read(config.path()).unwrap().is_empty());
}

#[test]
fn a_pool_whose_runner_could_not_all_be_removed_stays_to_be_removed_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &desktop(),
    )
    .unwrap();
    fake.set("rm-fails-volume", "1");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    let removed = remove(config.path(), &fake.docker(), "first", None)
        .unwrap()
        .unwrap();
    assert!(!removed.forgotten);
    assert_eq!(runners::pools(config.path()).unwrap().len(), 1);
    std::fs::remove_file(fake.docker().program().with_file_name("rm-fails-volume")).unwrap();
    assert!(
        remove(config.path(), &fake.docker(), "first", None)
            .unwrap()
            .unwrap()
            .forgotten
    );
    assert!(runners::pools(config.path()).unwrap().is_empty());
}

#[test]
fn a_pool_with_no_runner_is_forgotten_and_one_never_added_is_refused() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    assert!(remove(config.path(), &fake.docker(), "first", None).is_err());
    runners::record_pool(config.path(), &pool("first", Set::default())).unwrap();
    assert_eq!(
        remove(config.path(), &fake.docker(), "first", None).unwrap(),
        None
    );
    assert!(runners::pools(config.path()).unwrap().is_empty());
    assert_eq!(fake.file("log"), "");
}

#[test]
fn a_chat_is_kept_only_on_a_pool_this_machine_keeps_and_goes_with_its_end() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    crate::machine::update(config.path(), |store| store.remember(plane, 1)).unwrap();
    keep_chat_on_pool(config.path(), plane, 7, "first", "ide").unwrap();
    assert_eq!(
        chat_on_pool(config.path(), plane, 7),
        None,
        "a keep that lost a race with the pool's removal keeps nothing"
    );

    let fake = a_docker(&runner_answers());
    add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &desktop(),
    )
    .unwrap();
    keep_chat_on_pool(config.path(), plane, 7, "first", "ide").unwrap();
    assert_eq!(
        chat_on_pool(config.path(), plane, 7).map(|chat| chat.pool),
        Some("first".to_owned())
    );

    leave_chat_on_pool(config.path(), plane, 7).unwrap();
    assert_eq!(chat_on_pool(config.path(), plane, 7), None);
    assert_eq!(
        branches_to_fetch(config.path(), plane)["first"],
        std::collections::BTreeSet::from(["ide".to_owned()])
    );
    branches_fetched(config.path(), plane, "first", "ide").unwrap();
    assert!(branches_to_fetch(config.path(), plane).is_empty());
}

/// **A draining runner's work is owed while a project may still have some of it to fetch**
/// (#5393), and a chat kept on the pool's next runner holds nothing back. Nor does a record that
/// can't say which runner it is on: only the runner can say whether that chat runs there, so the
/// drain asks it, and a record read here never holds every older runner of the pool for ever.
#[test]
fn work_is_owed_from_a_draining_runner_until_its_fetch_and_a_chat_on_the_next_runner_owes_none() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    let chat = |runner: Option<&str>| crate::machine::ChatOnPool {
        pool: "first".to_owned(),
        workspace: "ide".to_owned(),
        runner: runner.map(str::to_owned),
        rest: Default::default(),
    };
    let owed = || -> Vec<std::path::PathBuf> {
        work_owed_from(config.path(), "first", "first-old")
            .unwrap()
            .into_iter()
            .map(|owing| owing.plane)
            .collect()
    };
    crate::machine::update(config.path(), |store| store.remember(plane, 1)).unwrap();
    assert!(owed().is_empty(), "nothing ran there");

    crate::machine::update(config.path(), |store| {
        store.keep_chat_on_pool(plane, 1, chat(Some("first-new")));
    })
    .unwrap();
    assert!(owed().is_empty(), "that chat is on the pool's next runner");

    crate::machine::update(config.path(), |store| {
        store.keep_chat_on_pool(plane, 2, chat(Some("first-old")));
    })
    .unwrap();
    assert_eq!(owed(), [plane], "a chat that ran there may have left work");
    assert_eq!(
        work_owed_from(config.path(), "first", "first-old").unwrap()[0].opened,
        1,
        "it says when the project was last opened (#5461)"
    );

    crate::machine::update(config.path(), |store| store.forget_chat_on_pool(plane, 2)).unwrap();
    crate::machine::update(config.path(), |store| {
        store.keep_chat_on_pool(plane, 3, chat(None));
    })
    .unwrap();
    assert!(
        owed().is_empty(),
        "a record that can't say is the runner's to answer, not owed here"
    );

    crate::machine::update(config.path(), |store| store.leave_chat_on_pool(plane, 3)).unwrap();
    assert_eq!(owed(), [plane], "its chat ended, and its fetch has not run");

    crate::machine::update(config.path(), |store| {
        store.branches_fetched(plane, "first", "ide");
    })
    .unwrap();
    assert!(owed().is_empty(), "its fetch ran");
}

/// **A chat whose record names no runner is listed for a runner too old to say what it holds**
/// (2026-11-26): only those of the pool, and none once the chat has left it.
#[test]
fn a_chat_recorded_with_no_runner_is_listed_for_its_pool_alone() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    let chat = |pool: &str, runner: Option<&str>| crate::machine::ChatOnPool {
        pool: pool.to_owned(),
        workspace: "ide".to_owned(),
        runner: runner.map(str::to_owned),
        rest: Default::default(),
    };
    let listed = || -> Vec<std::path::PathBuf> {
        chats_of_no_recorded_runner(config.path(), "first")
            .unwrap()
            .into_iter()
            .map(|owing| owing.plane)
            .collect()
    };
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(plane, 1, chat("first", Some("first-old")));
        store.keep_chat_on_pool(plane, 2, chat("second", None));
    })
    .unwrap();
    assert!(
        listed().is_empty(),
        "each record names its runner or another pool"
    );

    crate::machine::update(config.path(), |store| {
        store.keep_chat_on_pool(plane, 3, chat("first", None));
    })
    .unwrap();
    assert_eq!(listed(), [plane]);

    crate::machine::update(config.path(), |store| store.forget_chat_on_pool(plane, 3)).unwrap();
    assert!(listed().is_empty(), "its chat left the pool");
}

/// A chat started again on another of its pool's runners has left work on the one it was on.
#[test]
fn a_chat_kept_again_on_another_runner_of_its_pool_owes_what_it_left_on_the_first() {
    let mut store = crate::machine::Store::default();
    let plane = std::path::Path::new("/planes/a");
    store.remember(plane, 1);
    let chat = |runner: Option<&str>| crate::machine::ChatOnPool {
        pool: "first".to_owned(),
        workspace: "ide".to_owned(),
        runner: runner.map(str::to_owned),
        rest: Default::default(),
    };
    store.keep_chat_on_pool(plane, 1, chat(Some("first-old")));
    assert!(store.recent(plane).unwrap().branches_to_fetch.is_empty());

    store.keep_chat_on_pool(plane, 1, chat(Some("first-new")));

    let recent = store.recent(plane).unwrap();
    assert_eq!(recent.chats_on_pools[&1], chat(Some("first-new")));
    assert!(recent.branches_to_fetch["first"].contains("ide"));
}

#[test]
fn a_workspace_set_to_run_on_a_pool_runs_there_once_the_pool_is_kept_and_nowhere_before() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store.set_chats_run_on(plane, "ide", Some("first")).unwrap();
    })
    .unwrap();
    // Another workspace, and a chat at the project's root, run here.
    assert_eq!(runs_on(config.path(), plane, Some("fleet")), Ok(None));
    assert_eq!(runs_on(config.path(), plane, None), Ok(None));
    // A pool this machine does not keep runs nothing, and says it is missing.
    let refused = runs_on(config.path(), plane, Some("ide")).unwrap_err();
    assert!(refused.contains("not on this machine"), "{refused}");
    assert_eq!(
        workspaces_on_pools(config.path(), plane),
        [("first".to_owned(), vec!["ide".to_owned()])].into()
    );
    // A pool it keeps runs the workspace's chats.
    let fake = a_docker(&runner_answers());
    add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &desktop(),
    )
    .unwrap();
    assert_eq!(
        runs_on(config.path(), plane, Some("ide")),
        Ok(Some("first".to_owned()))
    );
    // What its removal asks about names the workspace, in its project, and nothing else.
    crate::machine::update(config.path(), |store| {
        store.remember(std::path::Path::new("/planes/b"), 2);
    })
    .unwrap();
    assert_eq!(
        named_by(config.path(), "first").unwrap(),
        [(
            plane.to_path_buf(),
            crate::machine::NamingPool {
                project: false,
                workspaces: vec!["ide".to_owned()],
            }
        )]
    );
    // Removing the pool runs the workspace's chats here again.
    remove(config.path(), &fake.docker(), "first", None).unwrap();
    assert_eq!(runs_on(config.path(), plane, Some("ide")), Ok(None));
    assert!(workspaces_on_pools(config.path(), plane).is_empty());
    assert!(named_by(config.path(), "first").unwrap().is_empty());
}

#[test]
fn a_machine_store_that_cannot_be_read_never_says_nothing_names_a_pool() {
    let config = tempfile::tempdir().unwrap();
    let elsewhere = config.path().join("elsewhere.json");
    std::fs::write(&elsewhere, br#"{"version":1,"at":0,"recents":[]}"#).unwrap();
    std::fs::create_dir_all(crate::machine::dir(config.path())).unwrap();
    std::os::unix::fs::symlink(&elsewhere, crate::machine::file(config.path())).unwrap();
    assert!(named_by(config.path(), "first").is_err());
}

/// The runner image of the desktop's new version, purlis's own.
const NEW: &str = "ghcr.io/purlis/purlis-runner@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// `fake` makes the runner `name` of `image` from now on, and pairs it as `answers`.
fn makes(fake: &FakeDocker, name: &str, image: &str, answers: &Pinned) {
    let mut inspect = inspected_ours();
    inspect[0]["Config"]["Image"] = image.into();
    inspect[0]["Image"] = image.rsplit_once('@').unwrap().1.into();
    inspect[0]["Config"]["Labels"]["purlis.runner"] = name.into();
    // Made by this desktop, so under its tag (#7192).
    let name = &format!("{name}-{}", crate::dockerpool::device_tag(OURS));
    inspect[0]["Name"] = format!("/purlis-runner-{name}").into();
    inspect[0]["Mounts"][0]["Name"] = format!("purlis-runner-{name}-home").into();
    fake.set("inspect", &inspect.to_string());
    fake.set(
        "volume",
        &serde_json::json!([{
            "Name": format!("purlis-runner-{name}-home"),
            "Driver": "local",
            "Options": null,
            "Labels": null
        }])
        .to_string(),
    );
    fake.set(
        "paired",
        &format!("{}\n", crate::runnerlink::to_line(answers)),
    );
}

/// A pool of purlis's own image, added, whose runner is `first`.
fn a_pool_added(config: &Path, fake: &FakeDocker, ours: &Pinned) -> Kept {
    add(config, &fake.docker(), &pool("first", Set::default()), ours).unwrap()
}

#[test]
fn after_an_update_a_pool_gets_a_runner_of_the_desktops_version_beside_the_old_one() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    assert_eq!(successor, "first-fedcba98");
    let answers = successor_answers();
    makes(&fake, &successor, NEW, &answers);

    let kept = follow(config.path(), &fake.docker(), "first", &new_image, &ours)
        .unwrap()
        .expect("a runner made beside the old one");

    assert_eq!(kept.name(), successor);
    assert_eq!(kept.of.as_deref(), Some("first"));
    assert_eq!(kept.pinned, answers);
    // New chats start on the new runner; the old one drains, and is kept.
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        successor
    );
    let draining = runners::draining(config.path()).unwrap();
    assert_eq!(draining.len(), 1);
    assert_eq!(draining[0].made, old.made);
    assert_eq!(
        runners::pools(config.path()).unwrap()[0].image(),
        &new_image
    );
    // Asked again, nothing more is made.
    let log = fake.file("log");
    assert!(
        follow(config.path(), &fake.docker(), "first", &new_image, &ours)
            .unwrap()
            .is_none()
    );
    assert_eq!(fake.file("log"), log);
}

/// The runner image's inspect, saying `contract` in its runner contract label, or none.
fn image_saying(contract: Option<&str>) -> String {
    let mut image = serde_json::json!([{
        "Config": {"User": "10001:10001", "Env": ["PATH=/usr/bin", "HOME=/home/purlis"]}
    }]);
    if let Some(contract) = contract {
        image[0]["Config"]["Labels"] =
            serde_json::json!({ "dev.purlis.runner-contract": contract });
    }
    image.to_string()
}

/// **An update keeps a runner that keeps this build's contract** (#10066, ruled 2026-12-20): no
/// runner is made beside it and no new home, so the sign-ins in its home stay where they are.
#[test]
fn after_an_update_a_runner_that_keeps_the_contract_is_kept_with_its_home() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    fake.set(
        "image",
        &image_saying(Some(&crate::runnerimage::contract())),
    );
    let old = a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    makes(
        &fake,
        &crate::dockerpool::successor_name("first", &new_image),
        NEW,
        &successor_answers(),
    );
    std::fs::write(fake.file_path("log"), "").unwrap();

    let kept =
        follow_when_needed(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();

    assert!(kept.is_none(), "{kept:?}");
    let log = fake.file("log");
    assert!(!log.lines().any(|line| line.starts_with("run ")), "{log}");
    assert!(!log.contains("volume create"), "{log}");
    assert!(!log.contains("rm "), "{log}");
    assert_eq!(runners::read(config.path()).unwrap(), vec![old.clone()]);
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().made,
        old.made
    );
    assert!(runners::draining(config.path()).unwrap().is_empty());
    assert_ne!(
        runners::pools(config.path()).unwrap()[0].image(),
        &new_image
    );
}

/// **An update past what the runner keeps moves the pool as before** (#10066): a runner whose
/// image says an older contract, or none as one built before the label, gets a runner of this
/// version beside it, and drains.
#[test]
fn after_an_update_past_the_runners_contract_the_pool_follows_as_before() {
    for said in [None, Some("session-1.link-1.runner-0")] {
        let config = tempfile::tempdir().unwrap();
        let ours = desktop();
        let fake = a_docker(&runner_answers());
        fake.set("image", &image_saying(said));
        let old = a_pool_added(config.path(), &fake, &ours);
        let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
        let successor = crate::dockerpool::successor_name("first", &new_image);
        makes(&fake, &successor, NEW, &successor_answers());

        let kept = follow_when_needed(config.path(), &fake.docker(), "first", &new_image, &ours)
            .unwrap()
            .unwrap_or_else(|| panic!("a runner saying {said:?} is followed"));

        assert_eq!(kept.name(), successor);
        let draining = runners::draining(config.path()).unwrap();
        assert_eq!(draining.len(), 1, "{said:?}");
        assert_eq!(draining[0].made, old.made);
        assert_eq!(
            runners::pools(config.path()).unwrap()[0].image(),
            &new_image
        );
    }
}

/// **The person's Update runner moves the pool whatever its runner keeps** (#10066): a runner
/// that keeps this build's contract still gets a runner of the newer image beside it.
#[test]
fn update_runner_moves_a_pool_whose_runner_keeps_the_contract() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    fake.set(
        "image",
        &image_saying(Some(&crate::runnerimage::contract())),
    );
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());

    let kept = follow(config.path(), &fake.docker(), "first", &new_image, &ours)
        .unwrap()
        .expect("the person's press moves it");

    assert_eq!(kept.name(), successor);
    assert_eq!(runners::draining(config.path()).unwrap().len(), 1);
}

/// **An Update runner pressed while the pool's kind changed never runs over the change**
/// (#10241): it read the pool's kind before the change was kept, so the image it holds is of the
/// kind the pool had. It moves nothing, and new chats start on the image that builds code.
#[test]
fn an_update_to_the_kind_a_pool_had_is_refused_once_its_kind_changed() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let builds = crate::dockerpool::Image::pinned(NEW).unwrap();
    let on_it = crate::dockerpool::successor_name("first", &builds);
    makes(&fake, &on_it, NEW, &successor_answers());
    change_kind(
        config.path(),
        &fake.docker(),
        "first",
        crate::runnerimage::Kind::DevLane,
        &builds,
        &ours,
    )
    .unwrap()
    .expect("a runner of the image that builds code");
    let log = fake.file("log");

    // The runner image Update runner read before the change ended.
    let chats = "ghcr.io/purlis/purlis-runner@sha256:\
                 00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let chats = crate::dockerpool::Image::pinned(chats).unwrap();
    let refused = follow(config.path(), &fake.docker(), "first", &chats, &ours);

    assert_eq!(fake.file("log"), log, "Docker is asked for nothing");
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("builds code"), "{why}");
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        on_it
    );
    let pool = &runners::pools(config.path()).unwrap()[0];
    assert_eq!(pool.image(), &builds);
    assert_eq!(pool.image_kind(), crate::runnerimage::Kind::DevLane);
}

#[test]
fn a_pool_of_a_teams_own_image_is_never_moved() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let team = "registry.example/team/runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let mut inspect = inspected_ours();
    inspect[0]["Config"]["Image"] = team.into();
    fake.set("inspect", &inspect.to_string());
    let pool = Pool::new(
        "first",
        crate::dockerpool::Image::pinned(team).unwrap(),
        Set::default(),
    )
    .unwrap();
    add(config.path(), &fake.docker(), &pool, &ours).unwrap();
    let log = fake.file("log");

    let refused = follow(
        config.path(),
        &fake.docker(),
        "first",
        &crate::dockerpool::Image::pinned(NEW).unwrap(),
        &ours,
    )
    .unwrap_err();
    assert!(
        refused.to_string().contains("not purlis's own"),
        "{refused}"
    );
    assert_eq!(fake.file("log"), log, "nothing was made");
    assert!(runners::draining(config.path()).unwrap().is_empty());
}

/// **The person moves a pool to a team's own image, and back to purlis's** (#10265): each makes a
/// runner beside the old one, which drains. An update in between still leaves the team's alone.
#[test]
fn the_person_moves_a_pool_to_a_teams_own_image_and_back() {
    const TEAM: &str = "registry.example/team/runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    // Each runner made has a device id of its own.
    let moved = |to: &str, device: &str| {
        let image = crate::dockerpool::Image::pinned(to).unwrap();
        let successor = crate::dockerpool::successor_name("first", &image);
        let answers = Pinned {
            device: device.into(),
            ..successor_answers()
        };
        makes(&fake, &successor, to, &answers);
        let kind = crate::runnerimage::Kind::Runner;
        let kept = change_kind(config.path(), &fake.docker(), "first", kind, &image, &ours)
            .unwrap()
            .expect("a runner of the image the person chose");
        assert_eq!(kept.name(), successor);
        assert_eq!(runners::pools(config.path()).unwrap()[0].image(), &image);
    };

    moved(TEAM, "01JB0RUNNER0000000000000001");
    assert_eq!(runners::draining(config.path()).unwrap().len(), 1);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let refused = follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap_err();
    assert!(
        refused.to_string().contains("not purlis's own"),
        "{refused}"
    );

    moved(NEW, "01JB0RUNNER0000000000000002");
}

#[test]
fn a_new_runner_that_does_not_pair_is_taken_back_and_the_pool_stays_as_it_was() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    makes(
        &fake,
        &crate::dockerpool::successor_name("first", &new_image),
        NEW,
        &successor_answers(),
    );
    fake.set("paired", "not a pin\n");

    assert!(follow(config.path(), &fake.docker(), "first", &new_image, &ours).is_err());

    assert!(fake.file("log").contains("container rm --force"));
    assert_eq!(runners::read(config.path()).unwrap(), vec![old.clone()]);
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().made,
        old.made
    );
}

/// **A follow carries no sign-in while the old runner has chats** (#4055, ruled 2026-10-30): the
/// new runner is made and paired with nothing of the old runner's home, so a sign-in is never
/// held by both; a new chat on the new runner asks to sign in there.
#[test]
fn a_follow_carries_no_sign_in_to_the_new_runner() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    std::fs::write(fake.file_path("log"), "").unwrap();

    follow(config.path(), &fake.docker(), "first", &new_image, &ours)
        .unwrap()
        .expect("moved");

    let log = fake.file("log");
    assert!(log.contains("--pair"), "{log}");
    assert!(!log.contains("-copy "), "{log}");
    assert!(!log.contains("target=/from"), "{log}");
}

/// A runner that answers for no profile.
fn says_nothing(_: &Kept, _: &str) -> Result<Option<Standing>, String> {
    Err("the runner says nothing".to_owned())
}

/// The runner `first`, on which `work` is signed in and `spare` is not.
fn work_is_signed_in(_: &Kept, profile: &str) -> Result<Option<Standing>, String> {
    Ok(match profile {
        "work" => Some(Standing::SignedIn),
        "spare" => Some(Standing::SignedOut),
        _ => None,
    })
}

/// A pool `first` that keeps the profiles `work` and `spare`, moved to a new image as `stands`
/// says where each stood: the runner new chats start on. The log is emptied.
fn followed_from(config: &Path, fake: &FakeDocker, stands: &Stands<'_>) -> Kept {
    let ours = desktop();
    // As a runner made since the mark, so its drain may carry.
    fake.set("engine", "engine-a\n");
    home_prints(fake, HOME_CREATED);
    a_pool_added(config, fake, &ours);
    let chosen = vec!["work".to_owned(), "spare".to_owned()];
    runners::set_pool_profiles(config, "first", Some(chosen)).unwrap();
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(fake, &successor, NEW, &successor_answers());
    std::fs::write(fake.file_path("log"), "").unwrap();
    follow_with(
        config,
        &fake.docker(),
        "first",
        To::Same(crate::runnerimage::Kind::Runner, &new_image),
        &ours,
        &crate::dockerpool::remade_name,
        stands,
    )
    .unwrap()
    .expect("moved");
    runners::runner_for(config, "first").unwrap()
}

/// **A runner remade on update names the profiles to sign in again** (#10174): the ones signed in
/// on the runner it replaced, by name alone, and no sign-in is copied while that one drains.
/// Seen red: the new runner named none, and the profile was found signed out.
#[test]
fn a_runner_remade_on_update_names_the_profiles_to_sign_in_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());

    let new = followed_from(config.path(), &fake, &work_is_signed_in);

    assert_eq!(new.sign_in_again, ["work"]);
    let log = fake.file("log");
    assert!(!log.contains("-copy "), "{log}");
}

/// **A replaced runner that cannot say where its profiles stand names each one chosen for the
/// pool** (#10174): one of them may have been signed in, and none is on the new runner.
#[test]
fn a_replaced_runner_that_cannot_say_names_every_profile_chosen_for_the_pool() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());

    let new = followed_from(config.path(), &fake, &says_nothing);

    assert_eq!(new.sign_in_again, ["work", "spare"]);
}

/// **Once the drain carries the sign-ins, none is to be signed in again** (#10174).
#[test]
fn a_drain_that_carries_the_sign_ins_leaves_none_to_sign_in_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    let new = followed_from(config.path(), &fake, &work_is_signed_in);
    assert_eq!(new.sign_in_again, ["work"], "noted as it followed");

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    let log = fake.file("log");
    assert!(log.contains("-copy "), "{log}");
    let new = runners::runner_for(config.path(), "first").unwrap();
    assert!(new.sign_in_again.is_empty(), "{new:?}");
}

/// **A drain that may carry nothing leaves the profiles named** (#10174): the old runner and its
/// sign-ins are gone, so the new runner's note is what says it.
#[test]
fn a_drain_that_carries_nothing_leaves_the_profiles_to_sign_in_again_named() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    followed_from(config.path(), &fake, &work_is_signed_in);
    let old = runners::named(config.path(), "first").unwrap().unwrap();
    crate::runnertaint::mark(config.path(), &old.made.container).unwrap();

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(runners::named(config.path(), "first").unwrap().is_none());
    let new = runners::runner_for(config.path(), "first").unwrap();
    assert_eq!(new.sign_in_again, ["work"]);
}

/// **A profile the replaced runner cannot tell of is named** (#10174): a runner too old to be asked
/// without fetching answers so of each, and those are the ones an update remakes.
#[test]
fn a_profile_the_replaced_runner_cannot_tell_of_is_named_to_sign_in_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());

    let new = followed_from(config.path(), &fake, &|_: &Kept, profile: &str| {
        Ok(Some(if profile == "work" {
            Standing::CannotTell
        } else {
            Standing::SignedOut
        }))
    });

    assert_eq!(new.sign_in_again, ["work"]);
}

/// **A carry takes off only the names it brought** (#10174): `spare` was never signed in on the
/// runner that drains, which still named it itself, so its carry leaves it named.
#[test]
fn a_carry_leaves_a_profile_named_that_was_never_signed_in_on_the_runner_it_came_from() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    let new = followed_from(config.path(), &fake, &work_is_signed_in);
    {
        let locked = runners::lock(config.path());
        let spare = vec!["spare".to_owned()];
        let both = vec!["work".to_owned(), "spare".to_owned()];
        runners::note_sign_ins_wanted(config.path(), "first", spare, &locked).unwrap();
        runners::note_sign_ins_wanted(config.path(), new.name(), both, &locked).unwrap();
    }

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    let log = fake.file("log");
    assert!(log.contains("-copy "), "{log}");
    let new = runners::runner_for(config.path(), "first").unwrap();
    assert_eq!(new.sign_in_again, ["spare"]);
}

/// **A runner made again with nothing carried names every profile chosen for its pool** (#10174):
/// its home went with it, so it cannot be asked.
#[test]
fn a_runner_made_again_with_nothing_carried_names_the_profiles_to_sign_in_again() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_outside_purlis(config.path(), &fake, &ours, None);
    let chosen = vec!["work".to_owned()];
    runners::set_pool_profiles(config.path(), "first", Some(chosen)).unwrap();

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert!(!again.sign_ins_kept);
    assert_eq!(again.kept.sign_in_again, ["work"]);
    let wanted = runners::sign_ins_wanted(config.path()).unwrap();
    assert_eq!(wanted, [("first".to_owned(), vec!["work".to_owned()])]);
}

/// **A draining runner's sign-ins go to the pool's runner once it has no chat left** (#4055,
/// ruled 2026-10-30): carried from its home volume to the new runner's on the Docker host, and
/// only then is it removed with its volume, so the old copy goes and one runner holds each
/// sign-in.
#[test]
fn a_drained_runner_carries_its_sign_ins_to_the_pools_runner_then_goes_with_its_home() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();
    std::fs::write(fake.file_path("log"), "").unwrap();

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    let log = fake.file("log");
    let lines: Vec<&str> = log.lines().collect();
    let at = |what: &dyn Fn(&str) -> bool| lines.iter().position(|line| what(line));
    let copying = format!("--name purlis-runner-{successor}-19f34e7e-copy ");
    let copied = at(&|line| line.contains(&copying)).expect(&log);
    let removed =
        at(&|line| line == "volume rm --force purlis-runner-first-19f34e7e-home").expect(&log);
    assert!(copied < removed, "{log}");
    let copy = lines[copied];
    assert!(copy.starts_with("run --rm --network none"), "{copy}");
    assert!(
        copy.contains("type=volume,source=purlis-runner-first-19f34e7e-home,target=/from,readonly"),
        "{copy}"
    );
    assert!(
        copy.contains(&format!(
            "type=volume,source=purlis-runner-{successor}-19f34e7e-home,target=/to "
        )),
        "{copy}"
    );
    assert!(copy.contains(&format!(
        "purlis.desktop={}",
        runners::desktop_label(config.path())
    )));
    assert!(copy.contains(NEW), "{copy}");
}

/// A pool `first`, followed to a new image: its old runner `first` drains beside the successor.
/// The log is emptied.
fn a_pool_draining(config: &std::path::Path, fake: &FakeDocker) -> String {
    let ours = desktop();
    a_pool_added(config, fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(fake, &successor, NEW, &successor_answers());
    follow(config, &fake.docker(), "first", &new_image, &ours).unwrap();
    std::fs::write(fake.file_path("log"), "").unwrap();
    successor
}

/// [`a_pool_draining`], its draining runner's row keeping its engine and its home's making, as a
/// runner made since the mark does.
fn a_pool_draining_since_the_mark(config: &std::path::Path, fake: &FakeDocker) -> String {
    fake.set("engine", "engine-a\n");
    home_prints(fake, HOME_CREATED);
    a_pool_draining(config, fake)
}

/// **A runner made before the mark carries nothing** (ruled 2026-11-08): its row keeps no engine
/// or home, its image's purlis is older than the first a desktop can mark, or that cannot be read.
#[test]
fn a_runner_made_before_the_mark_carries_no_sign_ins() {
    let carried = |set_up: &dyn Fn(&std::path::Path, &FakeDocker)| {
        let config = tempfile::tempdir().unwrap();
        let fake = a_docker(&runner_answers());
        set_up(config.path(), &fake);
        drain(config.path(), &fake.docker(), "first", None).unwrap();
        fake.file("log").contains("-copy ")
    };
    assert!(
        carried(&|config, fake| {
            a_pool_draining_since_the_mark(config, fake);
        }),
        "made since the mark, it carries"
    );
    assert!(
        !carried(&|config, fake| {
            a_pool_draining(config, fake);
        }),
        "a row with no engine or home"
    );
    assert!(
        !carried(&|config, fake| {
            a_pool_draining_since_the_mark(config, fake);
            fake.set("version", "purlis 0.4.1 (release profile)\n");
        }),
        "an image older than the mark"
    );
    assert!(
        !carried(&|config, fake| {
            a_pool_draining_since_the_mark(config, fake);
            fake.set("version", "no purlis here\n");
        }),
        "an image whose version cannot be read"
    );
}

/// **The version is asked of the runner's image, never of its container** (ruled 2026-11-08): a
/// chat could have changed what the container's purlis says, and nothing changes the image pinned
/// by its digest.
#[test]
fn a_carry_asks_the_runners_image_its_version_and_not_its_container() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining_since_the_mark(config.path(), &fake);

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    let log = fake.file("log");
    let asked = log
        .lines()
        .find(|line| line.ends_with(" --version"))
        .expect("the version was asked");
    assert!(asked.starts_with("run --rm --network none "), "{asked}");
    assert!(
        asked.contains(&format!(
            "--read-only --entrypoint {} ",
            crate::dockerpool::PURLIS
        )),
        "{asked}"
    );
    assert!(
        !log.contains(&format!(
            "exec -i --user 10001:10001 {ID} /usr/local/bin/purlis --version"
        )),
        "{log}"
    );
}

#[test]
fn the_first_purlis_a_desktop_can_mark_is_0_5_0() {
    for since in ["0.5.0", "0.5.1", "0.6.0-rc.1", "1.0.0", "0.10.0+build"] {
        assert!(marked_since(since), "{since}");
    }
    for before in ["0.4.1", "0.4.99", "0.5", "", "v0.5.0", "0.5.0.1", "zero"] {
        assert!(!marked_since(before), "{before}");
    }
}

/// **A drained runner is unpaired before its sign-ins are carried** (#4146): nothing can link to
/// it while they go.
#[test]
fn a_drained_runner_is_unpaired_before_its_sign_ins_are_carried() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining_since_the_mark(config.path(), &fake);
    let log_at_unpair = std::cell::RefCell::new(None);
    let unpair = |_: &runners::Kept| {
        *log_at_unpair.borrow_mut() = Some(fake.file("log"));
        Ok(())
    };

    let removed = drain(config.path(), &fake.docker(), "first", Some(&unpair)).unwrap();

    assert_eq!(removed.peer, Some(Ok(())));
    let before = log_at_unpair.borrow().clone().expect("it was unpaired");
    assert!(!before.contains("-copy "), "{before}");
    assert!(fake.file("log").contains("-copy "));
}

/// **A drain whose removal failed does not carry again, nor unpair again** (#4146): the next
/// look only removes what is left.
#[test]
fn a_drain_whose_removal_failed_does_not_carry_again_at_the_next_look() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    fake.set("rm-fails-volume", "1");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");

    let unpaired = std::cell::Cell::new(0);
    let unpair = |_: &runners::Kept| {
        unpaired.set(unpaired.get() + 1);
        Ok(())
    };
    let first = drain(config.path(), &fake.docker(), "first", Some(&unpair)).unwrap();
    assert!(!first.forgotten, "{first:?}");
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(
        kept.carried && kept.unpaired,
        "marks kept across a read of the file"
    );

    std::fs::write(fake.file_path("log"), "").unwrap();
    drain(config.path(), &fake.docker(), "first", Some(&unpair)).unwrap();

    let log = fake.file("log");
    assert!(!log.contains("-copy "), "{log}");
    assert!(
        log.contains("volume rm --force purlis-runner-first-19f34e7e-home"),
        "{log}"
    );
    assert_eq!(unpaired.get(), 1);
}

/// **A running runner that was not unpaired stays, and nothing is carried from it** (#4146).
#[test]
fn a_running_runner_that_was_not_unpaired_stays_and_carries_nothing() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let unpair = |_: &runners::Kept| Err("it did not answer".to_owned());

    drain(config.path(), &fake.docker(), "first", Some(&unpair)).unwrap_err();

    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(!kept.carried && !kept.unpaired);
    let log = fake.file("log");
    assert!(
        !log.contains("-copy ") && !log.contains("volume rm"),
        "{log}"
    );
}

/// **A stopped runner cannot be unpaired, and is still drained** (#4146).
#[test]
fn a_stopped_runner_that_could_not_be_unpaired_is_drained() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining_since_the_mark(config.path(), &fake);
    let mut stopped = inspected_ours();
    stopped[0]["State"]["Running"] = false.into();
    fake.set("inspect", &stopped.to_string());
    let unpair = |_: &runners::Kept| Err("it is stopped".to_owned());

    let removed = drain(config.path(), &fake.docker(), "first", Some(&unpair)).unwrap();

    assert!(removed.forgotten, "{removed:?}");
    assert!(fake.file("log").contains("-copy "));
}

fn ran(running: bool, finished: Option<u64>) -> crate::dockerpool::Ran {
    crate::dockerpool::Ran {
        running,
        started: Some(1),
        finished,
    }
}

/// **What a look makes of a draining runner, by what Docker says now against what it said as the
/// drain began.** `None` is a row from before that was noted, and `Some(0)` a container that had
/// never stopped.
#[test]
fn only_a_stop_noted_before_its_drain_began_says_a_stopped_runner_ran_no_chat() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    let cases = [
        // Ran through its drain so far: it alone can say.
        (Some(0), ran(true, None), DrainLook::Ask),
        (Some(7), ran(true, Some(7)), DrainLook::Ask),
        (None, ran(true, Some(7)), DrainLook::Ask),
        // Had stopped already, and has not run since.
        (Some(7), ran(false, Some(7)), DrainLook::StoppedBefore),
        // Stopped since, and still stopped.
        (Some(0), ran(false, Some(9)), DrainLook::Held),
        (Some(7), ran(false, Some(9)), DrainLook::Held),
        // Stopped since, and started again: what it lists says nothing of what the stop ended.
        (Some(0), ran(true, Some(9)), DrainLook::Held),
        (Some(7), ran(true, Some(9)), DrainLook::Held),
        // Docker no longer says when, or nothing was noted: not known to have run no chat.
        (Some(0), ran(false, None), DrainLook::Held),
        (None, ran(false, Some(7)), DrainLook::Held),
    ];
    for (last_stop, now, look) in cases {
        let kept = Kept {
            last_stop,
            ..kept.clone()
        };
        assert_eq!(drain_look(&kept, now), look, "{last_stop:?} {now:?}");
    }
}

/// Once no chat was left its removal began, and what follows of it is only its removal.
#[test]
fn a_runner_whose_removal_began_is_not_held() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    for removal in [
        Kept {
            carried: true,
            ..kept.clone()
        },
        Kept {
            carry_failed: true,
            ..kept.clone()
        },
    ] {
        assert_eq!(drain_look(&removal, ran(false, None)), DrainLook::NoChat);
    }
    let unpaired = Kept {
        unpaired: true,
        ..kept
    };
    assert_eq!(drain_look(&unpaired, ran(true, Some(9))), DrainLook::NoChat);
}

/// **A drain notes when its runner last stopped**, read by Docker as it begins, and the row keeps
/// it: `0` for a container that never stopped.
#[test]
fn a_drain_notes_when_its_runner_last_stopped() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    let ours = desktop();
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    let mut stopped: serde_json::Value = serde_json::from_str(&fake.file("inspect")).unwrap();
    stopped[0]["State"]["FinishedAt"] = "2026-11-01T00:00:00Z".into();
    fake.set("inspect", &stopped.to_string());

    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();

    let kept = runners::named(config.path(), "first").unwrap().unwrap();

    assert_eq!(kept.last_stop, Some(1_793_491_200));
}

/// A pool moved again notes only what this drain took: a row draining since before leaves as it
/// stands, or the stop that held it would read as one from before its drain.
#[test]
fn a_later_drain_leaves_an_earlier_runners_row_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let locked = runners::lock(config.path());
    runners::note_locked(
        config.path(),
        "first",
        |kept| kept.last_stop = None,
        &locked,
    )
    .unwrap();
    let before = before_a_drain(config.path(), &fake.docker(), "first");
    note_drains_began(config.path(), &before, &locked);
    drop(locked);

    let kept = runners::named(config.path(), "first").unwrap().unwrap();

    assert_eq!(kept.last_stop, None);
    assert!(before.iter().all(|(name, _)| name != "first"), "{before:?}");
}

/// **Neither an update nor a Replace holds a runner already stopped on its own** (#4633, ruled
/// 2026-11-02): each notes its stop, and what its home holds decides.
#[test]
fn no_drain_holds_a_runner_already_stopped_on_its_own() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let stopped = Some(ran(false, Some(7)));
    let before = [("first".to_owned(), stopped)];
    let locked = runners::lock(config.path());

    note_drains_began(config.path(), &before, &locked);

    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(!kept.held);
    assert_eq!(
        drain_look(&kept, ran(false, Some(7))),
        DrainLook::StoppedBefore
    );
}

/// **A held runner is the person's**: a look's drain refuses it, whatever Docker says now.
#[test]
fn a_look_never_removes_a_held_runner() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    hold(config.path(), "first").unwrap();

    let refused = drain(config.path(), &fake.docker(), "first", None).unwrap_err();

    assert!(refused.to_string().contains("is held"), "{refused}");
    assert!(runners::named(config.path(), "first").unwrap().is_some());
    assert!(remove_held(config.path(), &fake.docker(), "first", None).is_ok());
}

/// **Replace notes the stop of a runner it finds stopped, as it was before anything was made**:
/// read then, the answers after it are of the new runner. It is not held: its home decides.
#[test]
fn replacing_a_stopped_runner_notes_its_stop_and_leaves_it_to_its_home() {
    use crate::poollimits::LimitId;
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    runners::set_pool_limit(config.path(), "first", LimitId::Cpus, Some(1500)).unwrap();
    let next = "first-0a1b2c3d";
    makes(&fake, next, IMAGE_OF_FIRST, &successor_answers());
    let mut inspect: serde_json::Value = serde_json::from_str(&fake.file("inspect")).unwrap();
    inspect[0]["HostConfig"]["NanoCpus"] = 1_500_000_000_u64.into();
    fake.set("inspect", &inspect.to_string());
    let mut stopped = inspected_ours();
    stopped[0]["State"]["Running"] = false.into();
    stopped[0]["State"]["FinishedAt"] = "2026-11-01T00:00:00Z".into();
    fake.set("inspect-once", &stopped.to_string());

    replace_as(config.path(), &fake.docker(), "first", next, &ours)
        .unwrap()
        .unwrap();

    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(kept.draining && !kept.held, "{kept:?}");
    assert_eq!(kept.last_stop, Some(1_793_491_200));
}

/// A held runner whose container a prune took is still the person's to remove: what is left is
/// its home.
#[test]
fn a_held_runner_with_no_container_left_can_be_removed() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    hold(config.path(), "first").unwrap();
    fake.set("inspect", "no such container");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");

    let removed = remove_held(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(removed.forgotten, "{removed:?}");
}

/// **Nor does it take sign-ins from a home made since**, as a runner removed outside purlis does
/// not (#4167): a prune took its home too, and a volume of that name is someone else's.
#[test]
fn a_held_runner_gives_nothing_from_a_home_made_since() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);
    a_pool_draining(config.path(), &fake);
    hold(config.path(), "first").unwrap();
    fake.set("inspect", "no such container");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    home_prints(&fake, "2026-01-01T00:00:00Z");

    remove_held(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(
        !fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
}

/// **With no engine kept, a Docker that lists neither its container nor its home may be another
/// engine** (#4149): the press is refused, and the row stays to find it again.
#[test]
fn a_held_runner_docker_may_only_have_lost_sight_of_is_not_forgotten() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    hold(config.path(), "first").unwrap();
    fake.set("inspect", "no such container");
    fake.set("volumes", "");
    fake.set("containers", "");

    let refused = remove_held(config.path(), &fake.docker(), "first", None).unwrap_err();

    assert!(refused.to_string().contains("another"), "{refused}");
    assert!(runners::named(config.path(), "first").unwrap().is_some());
}

/// **The person removes a held runner, and only a held one**: its home goes as a drain's does.
#[test]
fn a_held_runner_is_removed_by_the_person_and_any_other_is_refused() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);

    let refused = remove_held(config.path(), &fake.docker(), "first", None).unwrap_err();
    assert!(refused.to_string().contains("is not held"), "{refused}");

    let mut stopped = inspected_ours();
    stopped[0]["State"]["Running"] = false.into();
    stopped[0]["State"]["FinishedAt"] = "2026-11-01T00:00:00Z".into();
    fake.set("inspect", &stopped.to_string());
    let removed = remove_held(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(removed.forgotten, "{removed:?}");
    assert!(runners::named(config.path(), "first").unwrap().is_none());
}

/// **A profile signed out of the pool is signed out on its draining runners too, and no drain
/// carries it** (#4121, #4145), what the sign-out did said runner by runner.
#[test]
fn signing_out_of_a_pool_reaches_its_draining_runners_and_nothing_is_carried_for_it() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining_since_the_mark(config.path(), &fake);
    // Docker answers for the draining runner, as it was made.
    fake.set("inspect", &inspected_ours().to_string());
    fake.set(
        "volume",
        r#"[{"Name":"purlis-runner-first-19f34e7e-home","Driver":"local","Options":null,"Labels":null}]"#,
    );

    let said = sign_out_draining(config.path(), &fake.docker(), "first", "work", &[]).unwrap();

    assert_eq!(said.len(), 1, "only the draining runner: {said:?}");
    assert_eq!(said[0].0, "first");
    said[0].1.as_ref().unwrap();
    assert!(fake.file("log").contains("profile sign-out work"));

    std::fs::write(fake.file_path("log"), "").unwrap();
    drain(config.path(), &fake.docker(), "first", None).unwrap();
    let log = fake.file("log");
    assert!(log.contains("-copy "), "{log}");
    assert!(
        log.split_whitespace().any(|word| word == "work"),
        "the carry names what it leaves: {log}"
    );
}

/// **A draining runner the sign-out could not reach carries nothing for it either** (#4145): the
/// mark is written first.
#[test]
fn a_draining_runner_a_sign_out_did_not_reach_carries_nothing_for_it() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    // Its container no longer answers as it was made, so its sign-out is refused.
    fake.set("inspect", "[]");

    let said = sign_out_draining(config.path(), &fake.docker(), "first", "work", &[]).unwrap();

    assert!(said[0].1.is_err(), "{said:?}");
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert_eq!(kept.signed_out, ["work"]);
}

/// **A second look of one sign-out runs the harness's on no runner the first answered for**
/// (#4298), and one that began to drain since is still reached.
#[test]
fn a_sign_out_runs_once_on_each_draining_runner() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    fake.set("inspect", &inspected_ours().to_string());
    fake.set(
        "volume",
        r#"[{"Name":"purlis-runner-first-19f34e7e-home","Driver":"local","Options":null,"Labels":null}]"#,
    );
    let first = sign_out_draining(config.path(), &fake.docker(), "first", "work", &[]).unwrap();
    assert_eq!(first.len(), 1);
    std::fs::write(fake.file_path("log"), "").unwrap();

    let second = sign_out_draining(config.path(), &fake.docker(), "first", "work", &first).unwrap();

    assert!(second.is_empty(), "{second:?}");
    let log = fake.file("log");
    assert!(!log.contains("profile sign-out"), "{log}");

    let unseen = [("another".to_owned(), Ok(()))];
    let reached = sign_out_draining(config.path(), &fake.docker(), "first", "work", &unseen);
    assert_eq!(reached.unwrap().len(), 1);
    assert!(fake.file("log").contains("profile sign-out work"));
}

/// A pool with one runner draining whose home its row knows, and whose carry and volume removal
/// both fail on Docker's error.
fn a_drain_docker_failed(config: &std::path::Path, fake: &FakeDocker) {
    fake.set("engine", "engine-a\n");
    home_prints(fake, HOME_CREATED);
    a_pool_draining(config, fake);
    // The fake has one volume, and making the successor printed over it.
    home_prints(fake, HOME_CREATED);
    fake.set("copy-fails", "");
    fake.set("rm-fails-volume", "1");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    let first = drain(config, &fake.docker(), "first", None).unwrap();
    assert!(!first.forgotten, "{first:?}");
    let kept = runners::named(config, "first").unwrap().unwrap();
    assert!(kept.carry_failed && !kept.carried, "kept across a read");
    std::fs::remove_file(fake.docker().program().with_file_name("copy-fails")).unwrap();
    std::fs::write(fake.file_path("log"), "").unwrap();
}

/// **A carry that failed on Docker's error is tried again at the next look** (#4298), where the
/// removal failed too and the runner is still there, and then not again.
#[test]
fn a_carry_docker_failed_is_tried_once_more_at_the_next_look() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_drain_docker_failed(config.path(), &fake);

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(fake.file("log").contains("-copy "), "{}", fake.file("log"));
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(kept.carried && !kept.carry_failed, "{kept:?}");

    std::fs::write(fake.file_path("log"), "").unwrap();
    drain(config.path(), &fake.docker(), "first", None).unwrap();
    assert!(!fake.file("log").contains("-copy "), "{}", fake.file("log"));
}

/// A second failure of Docker's ends the tries: a carry can hold the runners' lock for minutes.
#[test]
fn a_carry_docker_failed_twice_is_not_tried_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_drain_docker_failed(config.path(), &fake);
    fake.set("copy-fails", "");

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(fake.file("log").contains("-copy "), "{}", fake.file("log"));
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(kept.carried && !kept.carry_failed, "{kept:?}");
}

/// **A second try takes only the runner's own home** (#4298): its container may be gone by then,
/// and a volume of that name made since is not its.
#[test]
fn a_second_try_of_a_carry_takes_nothing_from_a_home_made_since() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_drain_docker_failed(config.path(), &fake);
    home_prints(&fake, "2026-01-01T00:00:00Z");

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(!fake.file("log").contains("-copy "), "{}", fake.file("log"));
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(kept.carried && !kept.carry_failed, "{kept:?}");
}

/// **A carry stopped by a rule is not Docker's failure**, and is not tried again (#4298).
#[test]
fn a_carry_a_rule_stopped_is_not_tried_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    crate::runnertaint::mark(config.path(), &kept.made.container).unwrap();
    fake.set("rm-fails-volume", "1");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(kept.carried && !kept.carry_failed, "{kept:?}");
}

/// **A sign-in that cannot be carried never holds the drain back** (#4055): the draining runner
/// is removed all the same, and its profiles are signed in again on the pool's runner.
#[test]
fn a_drained_runner_whose_sign_ins_are_not_carried_is_removed_all_the_same() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();
    fake.set("copy-fails", "");

    let removed = drain(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(removed.forgotten);
    assert!(
        fake.file("log")
            .contains("volume rm --force purlis-runner-first-19f34e7e-home"),
        "{}",
        fake.file("log")
    );
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        successor
    );
}

/// **No sign-in crosses to or from a runner a chat ran on without the sandbox**: not from one, so
/// a sign-in it could have changed reaches no later runner, and not to one, so none it never had
/// reaches it. The runner is removed all the same, and its profiles are signed in again.
#[test]
fn a_drain_carries_no_sign_in_to_or_from_a_runner_a_chat_ran_on_without_the_sandbox() {
    for marked_drained in [true, false] {
        let config = tempfile::tempdir().unwrap();
        let ours = desktop();
        let fake = a_docker(&runner_answers());
        a_pool_added(config.path(), &fake, &ours);
        let drained = runners::runner_for(config.path(), "first").unwrap();
        let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
        let successor = crate::dockerpool::successor_name("first", &new_image);
        makes(&fake, &successor, NEW, &successor_answers());
        follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();
        let new = runners::runner_for(config.path(), "first").unwrap();
        let marked = if marked_drained { &drained } else { &new };
        crate::runnertaint::mark(config.path(), &marked.made.container).unwrap();
        std::fs::write(fake.file_path("log"), "").unwrap();

        let removed = drain(config.path(), &fake.docker(), "first", None).unwrap();

        assert!(removed.forgotten);
        let log = fake.file("log");
        assert!(!log.contains("-copy "), "{marked_drained}: {log}");
        assert!(
            log.contains("volume rm --force purlis-runner-first-19f34e7e-home"),
            "{log}"
        );
    }
}

/// **A copy container an earlier carry left holds no later one back** (#4055): one of this
/// desktop's, of the pool's runner's copy name, is removed by its id before the carry runs.
#[test]
fn a_copy_container_an_earlier_carry_left_is_removed_before_the_next_carry() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();
    fake.set(
        "containers-full",
        &format!(
            "{LEFT} purlis-runner-{successor}-19f34e7e-copy {}\n",
            runners::desktop_label(config.path())
        ),
    );
    std::fs::write(fake.file_path("log"), "").unwrap();

    drain(config.path(), &fake.docker(), "first", None).unwrap();

    let log = fake.file("log");
    let left = log
        .find(&format!("container rm --force --volumes {LEFT}"))
        .expect(&log);
    let copied = log
        .find(&format!("--name purlis-runner-{successor}-19f34e7e-copy "))
        .expect(&log);
    assert!(left < copied, "{log}");
}

/// **A pool's runner suspends after the pool's own time** (#3471): the runner made as it is
/// added, and the one made beside it after an update.
#[test]
fn a_pools_runners_are_made_to_suspend_after_the_pools_own_time() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let twelve_hours = Set {
        suspend_after: Some(std::time::Duration::from_secs(12 * 60 * 60)),
        ..Set::default()
    };
    add(
        config.path(),
        &fake.docker(),
        &pool("first", twelve_hours),
        &ours,
    )
    .unwrap();
    let said = |log: &str| log.matches("serve --suspends-unlinked=12h").count();
    assert_eq!(said(&fake.file("log")), 1, "{}", fake.file("log"));

    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();
    assert_eq!(said(&fake.file("log")), 2, "{}", fake.file("log"));
}

/// **A runner that cannot be made for a pool with its own time says the likely cause**
/// (#3471): an image of an older purlis refuses the time and stops as it starts.
#[test]
fn a_runner_not_made_for_a_pool_with_its_own_time_names_an_older_image_as_the_likely_cause() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("run-fails", "");
    let own = Set {
        suspend_after: Some(std::time::Duration::from_secs(12 * 60 * 60)),
        ..Set::default()
    };
    let refused = add(
        config.path(),
        &fake.docker(),
        &pool("first", own),
        &desktop(),
    )
    .unwrap_err()
    .to_string();
    assert!(refused.contains("older than that setting"), "{refused}");
    assert!(runners::pools(config.path()).unwrap().is_empty());
    // A pool on the default says Docker's words alone.
    let refused = add(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &desktop(),
    )
    .unwrap_err()
    .to_string();
    assert!(!refused.contains("older than that setting"), "{refused}");
}

#[test]
fn only_a_draining_runner_is_drained_and_removing_the_pool_removes_every_runner_of_it() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();

    assert!(drain(config.path(), &fake.docker(), &successor, None).is_err());
    let removed = drain(config.path(), &fake.docker(), "first", None).unwrap();
    assert!(removed.forgotten);
    assert_eq!(runners::read(config.path()).unwrap().len(), 1);

    // A pool with a runner draining beside its own is removed whole.
    makes(&fake, "first", IMAGE_OF_FIRST, &runner_answers());
    remove(config.path(), &fake.docker(), "first", None).unwrap();
    assert!(runners::read(config.path()).unwrap().is_empty());
    assert!(runners::pools(config.path()).unwrap().is_empty());
}

const IMAGE_OF_FIRST: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// The id Docker gave a container a follow left behind.
const LEFT: &str = "1eff0000000000000000000000000000000000000000000000000000000000aa";

/// What a follow that stopped after Docker made the runner `name` left: its container, labelled
/// as that runner made by `desktop`, and its home volume.
fn left_behind(fake: &FakeDocker, name: &str, desktop: &str) {
    fake.set("containers", &format!("purlis-runner-{name}-19f34e7e\n"));
    fake.set(
        "containers-full",
        &format!("{LEFT} purlis-runner-{name}-19f34e7e {desktop}\n"),
    );
    fake.set("volumes", &format!("purlis-runner-{name}-19f34e7e-home\n"));
}

/// **A follow leaves no runner behind** (#2869): a container this desktop made, and the home
/// volume, of the new runner's name that a follow stopped short of keeping are removed by the
/// next one, the container by its id, which then makes the runner.
#[test]
fn a_container_and_volume_a_follow_left_behind_are_removed_by_the_next() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    left_behind(&fake, &successor, &runners::desktop_label(config.path()));

    let kept = follow(config.path(), &fake.docker(), "first", &new_image, &ours)
        .unwrap()
        .expect("the runner is made");

    assert_eq!(kept.name(), successor);
    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rm --force --volumes {LEFT}")),
        "{log}"
    );
    assert!(
        log.contains(&format!(
            "volume rm --force purlis-runner-{successor}-19f34e7e-home"
        )),
        "{log}"
    );
    // The runner it made carries this desktop's label.
    assert!(
        log.contains(&format!(
            "--label purlis.desktop={}",
            runners::desktop_label(config.path())
        )),
        "{log}"
    );
}

/// **What an add that was stopped left doesn't hold the pool's name** (D8): the next add makes its
/// runner under another name, and removes nothing, since a home left there may hold conversations.
#[test]
fn an_add_whose_runners_name_is_taken_there_makes_it_under_another() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    makes(&fake, AGAIN_NAMED, IMAGE_OF_FIRST, &runner_answers());
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");

    let kept = add_with(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &ours,
        &|_: &str| Ok(AGAIN_NAMED.to_owned()),
    )
    .unwrap();

    assert_eq!((kept.name(), kept.pool()), (AGAIN_NAMED, "first"));
    let log = fake.file("log");
    assert!(!log.contains(" rm "), "{log}");
}

/// **Another desktop's runner on the same Docker is never taken for a leftover** (#2869): a
/// container the same in every way but made by another config home, and its home volume, stay;
/// the follow is refused as it was before.
#[test]
fn a_runner_another_desktop_made_is_left_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    left_behind(&fake, &successor, "0123456789abcdef");

    assert!(follow(config.path(), &fake.docker(), "first", &new_image, &ours).is_err());

    let log = fake.file("log");
    assert!(!log.contains("container rm"), "{log}");
    assert!(!log.contains("volume rm"), "{log}");
}

/// A container made before runners were labelled with their desktop keeps the refusal.
#[test]
fn a_runner_made_before_the_desktop_label_is_left_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    left_behind(&fake, &successor, "<no value>");

    assert!(follow(config.path(), &fake.docker(), "first", &new_image, &ours).is_err());
    assert!(!fake.file("log").contains(" rm "), "{}", fake.file("log"));
}

/// **A container or volume a kept runner claims is never removed** (#2869): a runner kept under
/// the successor's name already is the pool's, and nothing of it is cleared.
#[test]
fn what_a_kept_runner_claims_is_left_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();
    let before = fake.file("log");

    // Moved to the image again, as a later look would after the pool's image was put back.
    assert!(
        clear_leftovers_of(
            config.path(),
            &fake.docker(),
            &successor,
            Some(&ours.device)
        )
        .unwrap()
        .is_none()
    );
    let after = fake.file("log");
    assert_eq!(
        after, before,
        "a kept runner's container or volume was touched"
    );
}

/// **A draining runner is reached as `<pool>/<runner>` until it is removed** (#2865): a link to
/// it carries on with its chats, while the pool's name still reaches only the pool's runner of
/// this version. A runner of the pool that is not draining, or one of another pool, is not
/// reached so.
#[test]
fn a_draining_runner_is_reached_under_its_pool_until_it_is_removed() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    makes(&fake, &successor, NEW, &successor_answers());
    follow(config.path(), &fake.docker(), "first", &new_image, &ours).unwrap();

    let (kept, draining) = runners::reachable(config.path(), "first").unwrap();
    assert_eq!((kept.name(), draining), (successor.as_str(), false));
    let (kept, draining) = runners::reachable(config.path(), "first/first").unwrap();
    assert_eq!((kept.name(), draining), ("first", true));
    for refused in [
        format!("first/{successor}"),
        "other/first".to_owned(),
        "first/nothing".to_owned(),
        "nothing-kept".to_owned(),
    ] {
        assert!(
            runners::reachable(config.path(), &refused).is_err(),
            "{refused}"
        );
    }

    // Once it is removed, it is reached no more.
    drain(config.path(), &fake.docker(), "first", None).unwrap();
    assert!(runners::reachable(config.path(), "first/first").is_err());
}

#[cfg(unix)]
mod cluster {
    use super::*;
    use crate::clusterpool::tests::FakeCluster;
    use crate::runners::{ClusterPool, Reached};
    use std::time::Duration;

    fn team(cluster: &FakeCluster) -> ClusterPool {
        ClusterPool::new(
            "team",
            Path::new("/home/ada/.kube/config"),
            "team",
            "default",
            "ada",
            cluster.pin(),
        )
        .unwrap()
    }

    fn file(config: &Path) -> serde_json::Value {
        let path = crate::machine::dir(config).join(crate::machine::RUNNERS_FILE);
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// What an add holds of the fake cluster's kubectl, a plain file: the name it is found by
    /// and, where a link on the way leads elsewhere (`/tmp` on macOS), its real file.
    fn held_kubectl(cluster: &FakeCluster) -> Vec<std::path::PathBuf> {
        let named = cluster.kubectl().program().to_path_buf();
        let real = named.canonicalize().expect("kubectl's real file");
        if real == named {
            vec![named]
        } else {
            vec![named, real]
        }
    }

    /// `team` added under `config`, and a second runner the fake cluster answers as from now on.
    fn added_and_a_second_runner(config: &Path, cluster: &FakeCluster) -> Pinned {
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config,
            &cluster.kubectl(),
            &team(cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let second = Pinned {
            device: "01JB0RUNNER000000000000001".into(),
            key: LinkKey::generate().unwrap().public(),
        };
        cluster.write("paired.txt", &crate::runnerlink::to_line(&second));
        second
    }

    /// **A cluster pool signs in with another context of the same cluster** (#10265), its runner
    /// and pin as they were; one that shows another operator key changes nothing.
    #[test]
    fn a_cluster_pool_is_reached_by_another_context_only_under_the_key_it_pins() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added_and_a_second_runner(config.path(), &cluster);
        let by = |cluster: &FakeCluster, context: &str| {
            let kubeconfig = Path::new("/home/ada/new.yaml");
            reach_cluster_by(
                config.path(),
                &cluster.kubectl(),
                "team",
                kubeconfig,
                context,
            )
        };
        let was = runners::cluster_runner_for(config.path(), "team")
            .unwrap()
            .unwrap();

        by(&cluster, "team-renamed").unwrap();

        let (pool, kept) = runners::cluster_runner_for(config.path(), "team")
            .unwrap()
            .unwrap();
        assert_eq!(pool.context(), "team-renamed");
        assert_eq!(
            pool.kubeconfig(),
            runners::kubeconfig_kept_at(config.path(), "team"),
            "its own copy, never the person's file"
        );
        assert_eq!(kept, was.1, "its runner stays");
        assert_eq!(pool.pin().unwrap(), was.0.pin().unwrap());

        // Another cluster's operator, under another key.
        let row = file(config.path());
        assert!(by(&FakeCluster::new(), "elsewhere").is_err());
        assert_eq!(file(config.path()), row);
    }

    /// **A chat's fresh runner is its own** (#3709): nothing that asks for the pool's runner
    /// finds it, the file names its chat, and it is asked for as a fresh claim.
    #[test]
    fn a_chats_fresh_runner_is_kept_beside_its_pools_own_and_found_by_the_chat_alone() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let second = added_and_a_second_runner(config.path(), &cluster);
        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", second.key);

        let kept = claim_fresh(
            config.path(),
            &cluster.kubectl(),
            "team",
            "01CHAT",
            of_a_project(),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();

        assert_eq!(kept.pinned, second);
        assert_eq!(kept.chat.as_deref(), Some("01CHAT"));
        assert!(
            kept.reached().starts_with("team/fresh-"),
            "{}",
            kept.reached()
        );
        let (_, pools_own) = runners::cluster_runner_for(config.path(), "team")
            .unwrap()
            .unwrap();
        assert_eq!(pools_own.pinned, cluster.runner);
        assert_eq!(
            runners::fresh_runner_of(config.path(), "01CHAT")
                .unwrap()
                .map(|(_, one)| one),
            Some(kept)
        );
        assert_eq!(file(config.path())["runners"][1]["chat"], "01CHAT");
        // Read back whole, from the file, by a purlis that knows the key.
        assert_eq!(runners::fresh_runners(config.path()).unwrap().len(), 1);
    }

    /// **A link to a chat's own runner is checked as one to its pool's is** (#3709): named whole, it
    /// finds that runner, the pool's pin is what vouches for it, and no other pool's name does.
    #[test]
    fn a_fresh_runner_is_reached_by_its_own_name_and_no_other() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let second = added_and_a_second_runner(config.path(), &cluster);
        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", second.key);
        let kept = claim_fresh(
            config.path(),
            &cluster.kubectl(),
            "team",
            "01CHAT",
            of_a_project(),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();

        let name = kept.link_name();
        let (_, found) = runners::cluster_runner_for(config.path(), &name)
            .unwrap()
            .unwrap();
        assert_eq!(found, kept);
        assert!(runners::cluster_runner_for(config.path(), "team/fresh-other").is_err());
        assert_eq!(
            runners::cluster_runner_for(config.path(), "other/fresh-x").unwrap(),
            None
        );
        // A link made for the pool's own runner is not this one's, nor the other way round.
        let (_, own) = runners::cluster_runner_for(config.path(), "team")
            .unwrap()
            .unwrap();
        assert_ne!(own.reached(), kept.reached());
    }

    #[test]
    fn a_fresh_runner_goes_with_its_chat_and_a_claim_left_keeps_its_record() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let second = added_and_a_second_runner(config.path(), &cluster);
        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", second.key);
        let chat = "01CHAT";
        claim_fresh(
            config.path(),
            &cluster.kubectl(),
            "team",
            chat,
            of_a_project(),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();

        release_fresh(config.path(), &cluster.kubectl(), chat).unwrap();

        assert!(deleted(&cluster));
        assert_eq!(runners::fresh_runner_of(config.path(), chat).unwrap(), None);
        assert!(
            runners::cluster_runner_for(config.path(), "team")
                .unwrap()
                .is_some()
        );
        // A chat with none has nothing to release.
        release_fresh(config.path(), &cluster.kubectl(), chat).unwrap();
    }

    #[test]
    fn a_runner_answering_as_the_pools_own_is_not_kept_as_a_fresh_one() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let _ = added_and_a_second_runner(config.path(), &cluster);
        cluster.write("paired.txt", &crate::runnerlink::to_line(&cluster.runner));
        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", cluster.runner.key);

        claim_fresh(
            config.path(),
            &cluster.kubectl(),
            "team",
            "01CHAT",
            of_a_project(),
            &desktop(),
            Duration::ZERO,
        )
        .expect_err("one runner is never two");

        assert_eq!(runners::fresh_runners(config.path()).unwrap(), []);
    }

    #[test]
    fn removing_a_pool_takes_its_chats_fresh_runners_with_it() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let second = added_and_a_second_runner(config.path(), &cluster);
        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", second.key);
        claim_fresh(
            config.path(),
            &cluster.kubectl(),
            "team",
            "01CHAT",
            of_a_project(),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();

        // Made again by someone: its cluster says what it held is gone.
        let mut another: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(cluster.path("claim.json")).unwrap())
                .unwrap();
        another["metadata"]["uid"] = serde_json::json!("0b2f1a54-4d7b-4a64-9c0e-000000000000");
        cluster.write("claim.json", &another.to_string());

        remove_cluster(
            config.path(),
            Some(&cluster.kubectl()),
            "team",
            Some(OURS),
            None,
        )
        .unwrap();

        assert!(
            cluster
                .calls()
                .contains(&format!("delete claims.runners.purlis.dev {claim}"))
        );
        assert_eq!(runners::fresh_runners(config.path()).unwrap(), []);
    }

    /// **No removal deletes a Claim that may hold a task's commits** (#4569): the person is told
    /// what is left and how to delete it.
    #[test]
    fn removing_a_pool_leaves_a_fresh_runner_still_at_work_and_says_so() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let second = added_and_a_second_runner(config.path(), &cluster);
        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", second.key);
        claim_fresh(
            config.path(),
            &cluster.kubectl(),
            "team",
            "01CHAT",
            of_a_project(),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();

        let left = remove_cluster(
            config.path(),
            Some(&cluster.kubectl()),
            "team",
            Some(OURS),
            None,
        )
        .unwrap();

        assert!(
            !cluster
                .calls()
                .contains(&format!("delete claims.runners.purlis.dev {claim}"))
        );
        assert!(left.expect("it says so").contains(&claim));
    }

    #[test]
    fn a_cluster_pool_is_added_with_its_runner_claimed_vouched_for_and_paired() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        let kept = add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(kept.pinned, cluster.runner);
        assert_eq!(kept.pod, claim);
        assert_eq!(kept.claimed.requester, crate::clusterpool::tests::REQUESTER);
        match runners::runner_of(config.path(), "team").unwrap() {
            Reached::Cluster(pool, runner) => {
                // Kept pointing at its own copy of the context.
                let copy = runners::kubeconfig_kept_at(config.path(), "team");
                let held = held_kubectl(&cluster);
                assert_eq!(
                    pool,
                    team(&cluster)
                        .kept_at(&copy)
                        .holding(held)
                        .unwrap()
                        .confirmed_by(crate::clusterpool::Confirmed::Pasted)
                );
                assert_eq!(runner, kept);
            }
            other => panic!("{other:?}"),
        }
        let file = file(config.path());
        let copy = runners::kubeconfig_kept_at(config.path(), "team");
        assert_eq!(
            file["pools"][0],
            serde_json::json!({
                "name": "team",
                "kind": "cluster",
                "kubeconfig": copy.display().to_string(),
                "context": "team",
                "pool": "default",
                "namespace": "ada",
                "operatorKey": cluster.operator.key().spelled(),
                "cluster": crate::clusterpool::tests::CLUSTER,
                "holds": held_kubectl(&cluster)
                    .iter()
                    .map(|it| it.display().to_string())
                    .collect::<Vec<_>>(),
                "keyConfirmed": "pasted",
            })
        );
        assert_eq!(file["runners"][0]["pool"], "cluster");
        assert_eq!(file["runners"][0]["claim"], claim.as_str());
        assert_eq!(
            runners::pool_names(config.path()).unwrap(),
            ["team".to_owned()]
        );
        // The claim is a kept one, made through the pool's own copy of the context.
        let calls = cluster.calls();
        assert!(
            calls.lines().any(|call| call.starts_with(&format!(
                "--kubeconfig {} --context team create",
                copy.display()
            ))),
            "{calls}"
        );
    }

    /// #4204: the opt-in is read from the admin's Pool as it is added, and the person chooses
    /// nothing. Whatever the pool handed in says, the cluster's word is what is recorded.
    #[test]
    fn a_cluster_pool_records_the_mint_opt_in_its_pool_says_as_it_is_added() {
        for (forge, recorded) in [
            (
                serde_json::json!({"appKeySecretRef": {"name": "org-app"}, "repos": ["acme/*"], "mintInCluster": true}),
                Some(true),
            ),
            (
                serde_json::json!({"appKeySecretRef": {"name": "org-app"}, "repos": ["acme/*"]}),
                None,
            ),
        ] {
            let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
            let claim = claim_name(OURS, "team");
            cluster.vouch("ada", &claim, &claim, cluster.runner.key);
            cluster.pool_says_forge(forge);
            add_cluster(
                config.path(),
                &cluster.kubectl(),
                &team(&cluster).minting_in_cluster(recorded.is_none()),
                Some(&cluster.pin().key.spelled()),
                &desktop(),
                Duration::ZERO,
            )
            .unwrap();
            let row = &file(config.path())["pools"][0];
            assert_eq!(
                row.get("mintInCluster").and_then(|it| it.as_bool()),
                recorded
            );
            match runners::runner_of(config.path(), "team").unwrap() {
                Reached::Cluster(pool, _) => {
                    assert_eq!(pool.mints_in_cluster(), recorded == Some(true));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    /// A Pool may opt in after it was added, and the opt-in reaches this machine at a link (#4330).
    #[test]
    fn a_pool_that_opts_in_later_is_kept_so_and_nothing_else_of_it_moves() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let before = file(config.path());
        assert!(runners::keep_cluster_minting(config.path(), "team", true).unwrap());
        let mut after = file(config.path());
        assert_eq!(after["pools"][0]["mintInCluster"], true);
        assert_eq!(after["pools"][0]["mintNoticeDue"], true);
        let row = after["pools"][0].as_object_mut().unwrap();
        row.remove("mintInCluster");
        row.remove("mintNoticeDue");
        assert_eq!(after, before);
        assert!(!runners::keep_cluster_minting(config.path(), "no-such-pool", true).unwrap());
    }

    /// The Notice of #4442: one for each change from asking to not asking, nothing for a change
    /// the other way or for reading the same again, and it lasts until it is put away.
    #[test]
    fn a_pool_that_begins_minting_has_one_notice_for_that_change() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let due = || runners::cluster_pools(config.path()).unwrap()[0].mint_notice_due();
        let keep =
            |opted_in| runners::keep_cluster_minting(config.path(), "team", opted_in).unwrap();
        assert!(!due(), "added as it asks, nothing is due");
        assert!(!keep(false), "still asking");
        assert!(keep(true), "the change is told");
        assert!(due());
        assert!(!keep(true), "read again, it is told no more");
        assert!(due(), "and stays due until it is put away");
        runners::put_away_mint_notice(config.path(), "team").unwrap();
        assert!(!due());
        assert!(
            !keep(true),
            "put away, the same state does not bring it back"
        );
        assert!(!due());
        assert!(
            keep(false),
            "back to asking is told, so a Notice standing goes"
        );
        assert!(!due());
        assert!(keep(true), "and the next change is told again");
        assert!(due());
        assert!(keep(false));
        assert!(!due(), "back to asking, what was due is not true now");
        runners::put_away_mint_notice(config.path(), "no-such-pool").unwrap();
    }

    /// A Pool that already mints when first seen follows what adding a pool says (#4442).
    #[test]
    fn a_pool_that_mints_as_it_is_added_has_no_notice() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        cluster.pool_says_forge(serde_json::json!({
            "appKeySecretRef": {"name": "org-app"}, "repos": ["acme/*"], "mintInCluster": true,
        }));
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(file(config.path())["pools"][0]["mintInCluster"], true);
        assert!(!runners::keep_cluster_minting(config.path(), "team", true).unwrap());
        assert!(
            file(config.path())["pools"][0]
                .get("mintNoticeDue")
                .is_none()
        );
    }

    /// A chat's start waits for its repos, and past its time goes on, the work finishing by itself
    /// (#4331).
    #[test]
    fn work_is_waited_for_at_most_its_time_and_goes_on_past_it() {
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = std::sync::Arc::clone(&finished);
        assert!(
            waited_at_most(Duration::from_secs(30), move || {
                done.store(true, std::sync::atomic::Ordering::SeqCst);
            })
            .unwrap()
        );
        assert!(finished.load(std::sync::atomic::Ordering::SeqCst));

        let (go, held) = std::sync::mpsc::channel::<()>();
        let (came, ended) = std::sync::mpsc::channel::<()>();
        assert!(
            !waited_at_most(Duration::from_millis(10), move || {
                let _ = held.recv();
                let _ = came.send(());
            })
            .unwrap()
        );
        go.send(()).unwrap();
        ended
            .recv_timeout(Duration::from_secs(30))
            .expect("it goes on past its time");
    }

    #[test]
    fn a_cluster_pool_naming_another_key_than_the_one_checked_is_not_added() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let checked = team(&cluster);
        cluster.names_key(&crate::clusterpool::tests::Operator::new().key());
        let why = add_cluster(
            config.path(),
            &cluster.kubectl(),
            &checked,
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap_err();
        assert!(why.to_string().contains("check the key again"), "{why}");
        assert!(runners::cluster_pools(config.path()).unwrap().is_empty());
        assert!(!cluster.calls().contains(" create "), "{}", cluster.calls());
    }

    /// **Every add is held to the key the person confirmed**, whoever calls it: with nothing pasted
    /// and no key made here, or a paste that isn't the Pool's key, nothing is kept or claimed, and a
    /// pool that says it was confirmed some other way is held to the same. The right paste is
    /// kept as how the pin was confirmed.
    #[test]
    fn an_add_pins_only_a_key_the_person_confirmed_whatever_the_caller_says() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let other = crate::clusterpool::tests::Operator::new().key().spelled();
        let claimed = team(&cluster).confirmed_by(crate::clusterpool::Confirmed::MadeHere);
        for pasted in [None, Some(""), Some(other.as_str())] {
            let why = add_cluster(
                config.path(),
                &cluster.kubectl(),
                &claimed,
                pasted,
                &desktop(),
                Duration::ZERO,
            )
            .unwrap_err();
            assert!(why.to_string().contains("nothing was pinned"), "{why}");
            assert!(runners::cluster_pools(config.path()).unwrap().is_empty());
            assert!(!cluster.calls().contains(" create "), "{}", cluster.calls());
        }
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        let right = cluster.pin().key.spelled().to_uppercase();
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&right),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let kept = runners::cluster_pools(config.path()).unwrap();
        assert_eq!(
            kept[0].confirmed(),
            Some(crate::clusterpool::Confirmed::Pasted)
        );
    }

    /// **A changed key asks again** (#4495): a Pool that names another key than the one pinned
    /// here, and that the pinned key didn't vouch for, reads as changed, with the key it names
    /// now; one the pinned key rolled to holds; one in another cluster says so.
    #[test]
    fn a_pool_naming_a_key_the_pinned_one_never_vouched_for_reads_as_changed() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let kubectl = cluster.kubectl();
        assert_eq!(
            pin_now(config.path(), &kubectl, "team", runners::now()),
            PinNow::Holds
        );
        let next = crate::clusterpool::tests::Operator::new();
        cluster.rolls_to(&next, runners::now() + 3600);
        assert_eq!(
            pin_now(config.path(), &kubectl, "team", runners::now()),
            PinNow::Holds
        );
        let other = crate::clusterpool::tests::Operator::new().key();
        cluster.names_key(&other);
        assert_eq!(
            pin_now(config.path(), &kubectl, "team", runners::now()),
            PinNow::Changed {
                named: other.spelled()
            }
        );
        cluster.write(
            "pool.json",
            &serde_json::json!({"status": {
                "signingKey": cluster.operator.key().spelled(),
                "cluster": "0f0f0f0f-0f0f-4f0f-8f0f-0f0f0f0f0f0f",
            }})
            .to_string(),
        );
        assert_eq!(
            pin_now(config.path(), &kubectl, "team", runners::now()),
            PinNow::OtherCluster
        );
        // Reading changes nothing kept.
        assert_eq!(
            runners::cluster_pools(config.path()).unwrap()[0]
                .pin()
                .unwrap(),
            cluster.pin()
        );
    }

    /// **Pinning again takes only the key the person confirmed** (#4495): the key the Pool names
    /// now, and only where it is the one they pasted. Another key, or another cluster, leaves the
    /// pin as it was; the key pinned again is what the next link checks.
    #[test]
    fn a_changed_key_is_pinned_again_only_as_the_person_confirmed_it_and_in_the_same_cluster() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let kubectl = cluster.kubectl();
        let pinned = || {
            runners::cluster_pools(config.path()).unwrap()[0]
                .pin()
                .unwrap()
        };
        let new = crate::clusterpool::tests::Operator::new();
        cluster.names_key(&new.key());

        let wrong = crate::clusterpool::tests::Operator::new().key().spelled();
        let why = pin_again(config.path(), &kubectl, "team", &wrong).unwrap_err();
        assert!(why.to_string().contains("isn't the one"), "{why}");
        assert_eq!(pinned(), cluster.pin(), "a refusal leaves the pin");

        cluster.write(
            "pool.json",
            &serde_json::json!({"status": {
                "signingKey": new.key().spelled(),
                "cluster": "0f0f0f0f-0f0f-4f0f-8f0f-0f0f0f0f0f0f",
            }})
            .to_string(),
        );
        let why = pin_again(config.path(), &kubectl, "team", &new.key().spelled()).unwrap_err();
        assert!(why.to_string().contains("another cluster"), "{why}");
        assert_eq!(pinned(), cluster.pin(), "another cluster leaves the pin");

        cluster.names_key(&new.key());
        let pasted = new
            .key()
            .spelled()
            .trim_start_matches("ed25519:")
            .to_uppercase();
        pin_again(config.path(), &kubectl, "team", &pasted).unwrap();
        assert_eq!(pinned().key, new.key());
        // How it was confirmed is kept with the pin.
        assert_eq!(
            runners::cluster_pools(config.path()).unwrap()[0].confirmed(),
            Some(crate::clusterpool::Confirmed::Pasted)
        );
        assert_eq!(
            pin_now(config.path(), &kubectl, "team", runners::now()),
            PinNow::Holds
        );
    }

    /// Nothing is pinned again for a pool this machine doesn't keep.
    #[test]
    fn a_pool_is_not_pinned_again_where_none_is_kept_by_that_name() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let why = pin_again(
            config.path(),
            &cluster.kubectl(),
            "team",
            &cluster.operator.key().spelled(),
        )
        .unwrap_err();
        assert!(
            why.to_string().contains("no cluster pool named team"),
            "{why}"
        );
    }

    #[test]
    fn a_runner_answering_another_key_than_the_vouched_one_is_not_kept_and_its_claim_goes() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, LinkKey::generate().unwrap().public());
        let why = add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap_err();
        assert!(why.to_string().contains("another key"), "{why}");
        assert!(runners::cluster_pools(config.path()).unwrap().is_empty());
        assert!(runners::cluster_runners(config.path()).unwrap().is_empty());
        assert!(
            cluster
                .calls()
                .contains(&format!("delete claims.runners.purlis.dev {claim}")),
            "{}",
            cluster.calls()
        );
    }

    #[test]
    fn removing_a_cluster_pool_deletes_its_claim_and_runs_its_workspaces_here_again() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let unpaired = std::cell::Cell::new(false);
        let unpair = |_: &ClusterPool, _: &runners::ClusterKept| {
            unpaired.set(true);
            Err("not linked".to_owned())
        };
        let left = remove_cluster(
            config.path(),
            Some(&cluster.kubectl()),
            "team",
            Some(OURS),
            Some(&unpair),
        )
        .unwrap();
        assert_eq!(left, None);
        assert!(unpaired.get());
        assert!(
            cluster
                .calls()
                .contains(&format!("delete claims.runners.purlis.dev {claim}")),
            "{}",
            cluster.calls()
        );
        assert!(runners::pool_names(config.path()).unwrap().is_empty());
        assert!(runners::cluster_runners(config.path()).unwrap().is_empty());
    }

    #[test]
    fn a_cluster_pool_runs_on_its_own_copy_of_the_context_and_its_removal_takes_the_copy() {
        use std::os::unix::fs::PermissionsExt;
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let source = config.path().join("kubeconfig");
        std::fs::write(&source, "the person's kubeconfig\n").unwrap();
        let pool =
            ClusterPool::new("team", &source, "team", "default", "ada", cluster.pin()).unwrap();
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &pool,
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let copy = runners::kubeconfig_kept_at(config.path(), "team");
        assert_eq!(
            std::fs::read_to_string(&copy).unwrap(),
            crate::clusterpool::tests::CONTEXT_KEPT
        );
        assert_eq!(
            std::fs::metadata(&copy).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // The kubeconfig it was taken from, changed later, changes nothing it runs.
        std::fs::write(&source, "changed since\n").unwrap();
        std::fs::remove_file(cluster.dir.path().join("calls")).unwrap();
        before_cluster_link(config.path(), &cluster.kubectl(), "team", runners::now()).unwrap();
        let calls = cluster.calls();
        assert!(!calls.contains(&source.display().to_string()), "{calls}");
        assert!(
            calls
                .lines()
                .all(|call| call.starts_with(&format!("--kubeconfig {} ", copy.display()))),
            "{calls}"
        );
        assert_eq!(
            std::fs::read_to_string(&copy).unwrap(),
            crate::clusterpool::tests::CONTEXT_KEPT
        );
        remove_cluster(
            config.path(),
            Some(&cluster.kubectl()),
            "team",
            Some(OURS),
            None,
        )
        .unwrap();
        assert!(!copy.exists());
    }

    #[test]
    fn a_pin_moved_by_a_roll_is_kept_and_a_claim_not_yet_signed_again_is_tried_again() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let next = crate::clusterpool::tests::Operator::new();
        let now = runners::now();
        cluster.rolls_to(&next, now + 24 * 3600);
        // The Claim not reconciled since the roll: this link alone is refused, not as a changed
        // key, and the moved pin is kept.
        let first = before_cluster_link(config.path(), &cluster.kubectl(), "team", now);
        assert!(
            matches!(first, Err(crate::clusterpool::Refused::NotVouched(_))),
            "{first:?}"
        );
        let kept = runners::cluster_pools(config.path()).unwrap();
        assert_eq!(kept[0].pin().unwrap().key, next.key());
        // Signed again, and the roll over: the kept pin links.
        cluster.vouch_signed("ada", &claim, &claim, cluster.runner.key, Some(&next));
        assert_eq!(
            before_cluster_link(config.path(), &cluster.kubectl(), "team", now),
            Ok(())
        );
        assert!(runners::cluster_runners(config.path()).unwrap().len() == 1);
    }

    /// The pool `team` added on the stand-in's cluster, its runner kept.
    fn added(config: &Path, cluster: &FakeCluster) {
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config,
            &cluster.kubectl(),
            &team(cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
    }

    /// **A sleeping cluster runner is read as asleep, and woken**: no one vouches for one asleep,
    /// which read as a runner purlis couldn't confirm as the person's.
    #[test]
    fn a_sleeping_cluster_runner_is_read_as_asleep_and_woken_from_pool_setup() {
        use crate::poolsetup::{Runner, SignIns};
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        let since = "2026-12-30T10:00:00Z";
        cluster.write(
            "claim.json",
            &serde_json::json!({"status": {"conditions": [
                {"type": "Ready", "status": "False", "reason": "Idle"},
                {"type": "Idle", "status": "True", "reason": "Idle", "lastTransitionTime": since},
                {"type": "KeyPublished", "status": "False", "reason": "NotVouched"},
            ]}})
            .to_string(),
        );
        let kubectl = cluster.kubectl();
        let here = crate::poolsetup::Here {
            config: config.path(),
            plane: None,
            docker: None,
            engine: Err("this test asks no Docker".into()),
            kubectl: Ok(&kubectl),
        };
        let kept = crate::poolsetup::cluster::pool_kept(&here, "team")
            .unwrap()
            .unwrap();
        assert_eq!(kept.runner, Runner::Asleep, "{kept:?}");
        assert_eq!(kept.sign_ins, SignIns::NotAsked, "{kept:?}");
        assert!(!cluster.calls().contains("patch"), "a look wakes nothing");

        wake_cluster_runner(config.path(), &kubectl, "team").unwrap();
        let calls = cluster.calls();
        let woken = calls.lines().find(|call| call.contains("patch claims"));
        assert!(woken.unwrap().contains(since), "{calls}");
    }

    /// **Only the cluster's word that a fresh runner is gone lets its work be given up** (#4569).
    #[test]
    fn a_fresh_runner_is_lost_only_where_its_claim_is_gone() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let second = added_and_a_second_runner(config.path(), &cluster);
        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", second.key);
        claim_fresh(
            config.path(),
            &cluster.kubectl(),
            "team",
            "01CHAT",
            of_a_project(),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();

        assert!(
            !fresh_runner_lost(config.path(), &cluster.kubectl(), "01CHAT").unwrap(),
            "its claim is there, and the operator vouches for its pod"
        );
        // Made again by someone: not the claim that held its work.
        let mut another: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(cluster.path("claim.json")).unwrap())
                .unwrap();
        another["metadata"]["uid"] = serde_json::json!("0b2f1a54-4d7b-4a64-9c0e-000000000000");
        cluster.write("claim.json", &another.to_string());
        assert!(fresh_runner_lost(config.path(), &cluster.kubectl(), "01CHAT").unwrap());
    }

    /// **A task's fresh runner relies on its operator's signed word, holding now, and silence is
    /// a no** (#4569).
    #[test]
    fn only_an_operator_that_says_so_keeps_a_fresh_runner_through_idle() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let _ = added_and_a_second_runner(config.path(), &cluster);
        let pool = runners::cluster_pools(config.path()).unwrap().remove(0);
        let now = runners::now();
        assert!(fresh_runners_stay(&pool, &cluster.kubectl(), now).is_err());

        let word = crate::clusterpool::OperatorWord {
            cluster: crate::clusterpool::tests::CLUSTER.to_owned(),
            capabilities: vec![crate::clusterpool::FRESH_RUNNERS_STAY.to_owned()],
            until: now + 600,
        }
        .text();
        let mut said: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(cluster.path("pool.json")).unwrap())
                .unwrap();
        said["status"]["capabilitiesVouch"] = serde_json::json!({
            "statement": word,
            "signature": cluster.operator.sign(&word),
        });
        cluster.write("pool.json", &said.to_string());
        assert_eq!(fresh_runners_stay(&pool, &cluster.kubectl(), now), Ok(()));
        // Read again later, once it ended: an operator rolled back signs it no more.
        assert!(fresh_runners_stay(&pool, &cluster.kubectl(), now + 600).is_err());

        cluster.write("pool.json", "not an answer");
        assert!(fresh_runners_stay(&pool, &cluster.kubectl(), now).is_err());
    }

    /// A start waits for its runner with no record kept yet, so its claim is never taken for a
    /// crash's while the longest wait can still be running, with half an hour to spare.
    #[test]
    fn a_fresh_claim_is_taken_for_a_crashs_only_well_past_the_longest_vouch_wait() {
        let longest = crate::poollimits::LimitId::VouchWait.limit();
        let longest = longest.unit.as_time(longest.most).unwrap().as_secs();
        assert!(
            ORPHAN_AFTER >= longest + 30 * 60,
            "{ORPHAN_AFTER} {longest}"
        );
    }

    /// **A fresh Claim a crash left with no record goes once it is old, and nothing else does**
    /// (#4569): a record is written before any chat starts there, so it never held work. One an
    /// earlier pool of the name left as it was removed, with its cluster out of reach, stays.
    #[test]
    fn a_fresh_claim_no_record_holds_is_deleted_once_old_and_only_then() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let added_at = judged(config.path()).paired;
        let at = |seconds: u64| {
            jiff::Timestamp::from_second(i64::try_from(seconds).unwrap())
                .unwrap()
                .strftime("%Y-%m-%dT%H:%M:%SZ")
                .to_string()
        };
        let now = added_at + 4 * 3600;
        let ours = crate::clusterpool::desktop_label(OURS);
        let named = |hash: &str| format!("{}-{hash}", claim_name(OURS, "team"));
        let item = |name: &str, desktop: &str, kept: bool, made: &str| {
            serde_json::json!({
                "metadata": {
                    "name": name,
                    "uid": "0b2f1a54-4d7b-4a64-9c0e-000000000001",
                    "creationTimestamp": made,
                    "annotations": {crate::clusterpool::DESKTOP_ANNOTATION: desktop},
                },
                "spec": {"pool": "team", "requester": "ada@example.com", "kept": kept},
            })
        };
        let old = at(added_at + 3600);
        cluster.write(
            "claims.json",
            &serde_json::json!({"items": [
                item(&named("0123abcd"), &ours, false, &old),
                // Made within the hour: a start may still be making it.
                item(&named("4567abcd"), &ours, false, &at(now - 60)),
                // Its runner still waits for a node or its image, as long as a start ever waits.
                item(&named("4567abce"), &ours, false, &at(now - 70 * 60)),
                // Another desktop's, a kept one, the pool's own, another pool's.
                item(&named("89abcdef"), "ffffffffffffffff", false, &old),
                item(&named("fedcba98"), &ours, true, &old),
                item(&claim_name(OURS, "team"), &ours, false, &old),
                item("someone-elses-0123abcd", &ours, false, &old),
                // Left by an earlier pool of this name as it was removed: it may hold work.
                item(&named("aaaabbbb"), &ours, false, &at(added_at - 3600)),
            ]})
            .to_string(),
        );

        let swept =
            || sweep_orphan_fresh_claims(config.path(), &cluster.kubectl(), OURS, now).unwrap();

        assert_eq!(swept(), vec![named("0123abcd")]);
    }

    /// **A claim a start is making now is never taken for a crash's, however old it is**: the
    /// machine may have slept while the start waited.
    #[test]
    fn a_fresh_claim_a_start_is_making_now_is_left_by_the_sweep() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let second = added_and_a_second_runner(config.path(), &cluster);
        let now = judged(config.path()).paired + 4 * 3600;
        let made = jiff::Timestamp::from_second(i64::try_from(now - 3 * 3600).unwrap()).unwrap();
        // Two claims alike but for the chat: one's start is under way, one's crashed.
        let item = |chat: &str| {
            serde_json::json!({
                "metadata": {
                    "name": fresh_claim_name(OURS, "team", chat),
                    "uid": "0b2f1a54-4d7b-4a64-9c0e-000000000001",
                    "creationTimestamp": made.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
                    "annotations": {
                        crate::clusterpool::DESKTOP_ANNOTATION:
                            crate::clusterpool::desktop_label(OURS),
                    },
                },
                "spec": {"pool": "team", "requester": "ada@example.com", "kept": false},
            })
        };
        cluster.write(
            "claims.json",
            &serde_json::json!({"items": [item("01CHAT"), item("01GONE")]}).to_string(),
        );
        // Not vouched for yet, so the start waits.
        cluster.write("claim.json", "{}");
        let made_before = cluster.calls().matches("create --filename").count();
        let (root, kubectl) = (config.path().to_path_buf(), cluster.kubectl());
        let starting = std::thread::spawn(move || {
            claim_fresh(
                &root,
                &kubectl,
                "team",
                "01CHAT",
                of_a_project(),
                &desktop(),
                Duration::from_secs(120),
            )
        });
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while cluster.calls().matches("create --filename").count() == made_before {
            assert!(!starting.is_finished(), "{:?}", starting.join());
            assert!(std::time::Instant::now() < until, "{}", cluster.calls());
            std::thread::sleep(Duration::from_millis(5));
        }

        let swept =
            || sweep_orphan_fresh_claims(config.path(), &cluster.kubectl(), OURS, now).unwrap();
        assert_eq!(swept(), vec![fresh_claim_name(OURS, "team", "01GONE")]);

        let claim = fresh_claim_name(OURS, "team", "01CHAT");
        cluster.vouch("ada", &claim, "fresh-pod", second.key);
        assert_eq!(starting.join().unwrap().unwrap().claimed.name, claim);
    }

    /// Where a fresh runner's work goes back to.
    fn of_a_project() -> runners::FreshOf {
        runners::FreshOf {
            plane: "01PROJECT".to_owned(),
            workspace: "app".to_owned(),
            root: None,
        }
    }

    fn deleted(cluster: &FakeCluster) -> bool {
        cluster.calls().contains("delete claims.runners.purlis.dev")
    }

    /// The runner kept for `team` under `config`, as a gate judged it.
    fn judged(config: &Path) -> runners::ClusterKept {
        runners::cluster_runner_for(config, "team")
            .unwrap()
            .expect("a cluster pool")
            .1
    }

    use crate::clusterpool::Refused as NotVouched;
    use crate::poollogins::Bound;

    fn vouches(_: &Path, _: &str) -> Result<String, NotVouched> {
        Ok("pod-uid-1".to_owned())
    }

    /// What a link to the runner kept for `team` under `config` reports.
    fn reached(config: &Path) -> String {
        runners::cluster_runner_for(config, "team")
            .unwrap()
            .expect("a cluster pool")
            .1
            .reached()
    }

    fn gate(config: &Path) -> Result<Option<Bound>, String> {
        let reached = reached(config);
        Bound::of_a_cluster_pool(config, "team", Some(reached.as_str()), &vouches)
    }

    /// **A cluster runner's sign-in runs its own `purlis profile sign-in` in the pod its pairing
    /// named** (#3819), through kubectl pointed at the pool's context, after the check every link
    /// makes; a runner not vouched for now runs nothing.
    #[test]
    fn a_cluster_runners_sign_in_runs_in_its_vouched_pod_after_the_links_check() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let claim = claim_name(OURS, "team");
        let login = cluster_sign_in(
            config.path(),
            &cluster.kubectl(),
            "team",
            &judged(config.path()),
            "work",
            None,
            crate::dockerpool::Typed::Driven,
        )
        .unwrap();
        assert_eq!(
            std::path::Path::new(&login.program),
            cluster.kubectl().program()
        );
        let pod = format!("pod/{claim}");
        let runners = crate::clusterpool::runner_namespace(crate::clusterpool::tests::REQUESTER);
        let at = login.args.iter().position(|arg| arg == "exec").unwrap();
        assert_eq!(
            login.args[at..],
            [
                "exec",
                "-i",
                "--namespace",
                &runners,
                "--container",
                "runner",
                &pod,
                "--",
                crate::dockerpool::PURLIS,
                "profile",
                "sign-in",
                "work",
                "--until-input-ends",
            ]
        );
        assert!(login.args.contains(&"--context".to_owned()));
        assert!(login.cleared.contains(&"KUBECONFIG".to_owned()));
        assert!(cluster.calls().contains("get claims.runners.purlis.dev"));

        let typed = cluster_sign_in(
            config.path(),
            &cluster.kubectl(),
            "team",
            &judged(config.path()),
            "work",
            Some("github-copilot"),
            crate::dockerpool::Typed::InATerminal,
        )
        .unwrap();
        assert!(typed.args.contains(&"-it".to_owned()));
        assert!(!typed.args.contains(&"--until-input-ends".to_owned()));
        assert!(
            typed
                .args
                .ends_with(&["--provider".to_owned(), "github-copilot".to_owned()])
        );

        // Its claim no longer vouched for: nothing to run.
        cluster.write("claim.json", "{}");
        assert!(
            cluster_sign_in(
                config.path(),
                &cluster.kubectl(),
                "team",
                &judged(config.path()),
                "work",
                None,
                crate::dockerpool::Typed::Driven,
            )
            .is_err()
        );
    }

    /// **A cluster runner's sign-in is pinned to the uid its pod had right before the exec**
    ///: the pod of that name read again once the exec reached it holds only where it is
    /// the same pod, not one made again under the name.
    #[test]
    fn a_cluster_sign_in_is_pinned_to_the_pod_it_had_right_before_the_exec() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let login = cluster_sign_in(
            config.path(),
            &cluster.kubectl(),
            "team",
            &judged(config.path()),
            "work",
            None,
            crate::dockerpool::Typed::Driven,
        )
        .unwrap();
        let pin = login.pin.clone().expect("a cluster sign-in is pinned");
        assert!(
            cluster.calls().contains("get pods"),
            "its uid read before: {}",
            cluster.calls()
        );
        assert_eq!(pin.holds(), Ok(()));
        assert!(login.line().is_err(), "never typed into a shell");

        cluster.write("pod.json", r#"{"metadata": {"uid": "pod-uid-2"}}"#);
        assert!(pin.holds().is_err_and(|why| why.contains("made again")));

        cluster.write("pod.json", "{}");
        assert!(pin.holds().is_err());
    }

    /// **A cluster runner's standing is its own `--check` in the vouched pod** (#4164); a runner
    /// not vouched for now is not asked.
    #[test]
    fn a_cluster_runners_standing_is_asked_in_its_vouched_pod_after_the_links_check() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        // What it answers is read by `standing_by_login`'s own test; here, what is asked.
        let _ = cluster_standing(
            config.path(),
            &cluster.kubectl(),
            "team",
            &judged(config.path()),
            "work",
        );
        assert!(
            cluster.calls().contains("sign-in work --check"),
            "{}",
            cluster.calls()
        );

        cluster.write("claim.json", "{}");
        assert!(
            cluster_standing(
                config.path(),
                &cluster.kubectl(),
                "team",
                &judged(config.path()),
                "work",
            )
            .is_err()
        );
    }

    /// **A cluster runner's version and sign-out are asked of its own `purlis` in the vouched pod**
    /// (#3819), after the check every link makes.
    #[test]
    fn a_cluster_runners_version_and_sign_out_run_its_own_purlis_after_the_links_check() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        cluster.write("paired.txt", "purlis 0.4.2 (release profile)\n");
        assert_eq!(
            cluster_runner_version(
                config.path(),
                &cluster.kubectl(),
                "team",
                &judged(config.path())
            ),
            Ok("0.4.2".to_owned())
        );
        assert!(cluster.calls().contains("/usr/local/bin/purlis --version"));
        cluster_sign_out(
            config.path(),
            &cluster.kubectl(),
            "team",
            &judged(config.path()),
            "work",
        )
        .unwrap();
        assert!(
            cluster
                .calls()
                .contains("/usr/local/bin/purlis profile sign-out work")
        );
        // A runner other than the one the gate judged: nothing runs there.
        let mut other = judged(config.path());
        other.pod = "another".into();
        let ran = cluster.calls().len();
        assert!(
            cluster_sign_out(config.path(), &cluster.kubectl(), "team", &other, "work").is_err()
        );
        assert!(!cluster.calls()[ran..].contains("sign-out"));
        cluster.write("paired.txt", "not a version\n");
        assert!(
            cluster_runner_version(
                config.path(),
                &cluster.kubectl(),
                "team",
                &judged(config.path())
            )
            .is_err()
        );
        cluster.write("claim.json", "{}");
        assert!(
            cluster_sign_out(
                config.path(),
                &cluster.kubectl(),
                "team",
                &judged(config.path()),
                "work"
            )
            .is_err()
        );
    }

    /// **A cluster runner's claim says whether its home outlives its pod** (#3819): a kept claim's
    /// does, a fresh one's does not, and only the claim this desktop kept is believed.
    #[test]
    fn a_cluster_runners_claim_says_whether_a_sign_in_there_outlives_its_pod() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let keeps = || claim_keeps_its_home_with(config.path(), &cluster.kubectl(), "team");
        let mut claim: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(cluster.dir.path().join("claim.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            keeps(),
            Ok(false),
            "a claim that does not say kept is fresh"
        );
        claim["spec"]["kept"] = true.into();
        cluster.write("claim.json", &claim.to_string());
        assert_eq!(keeps(), Ok(true));
        claim["spec"]["kept"] = "yes".into();
        cluster.write("claim.json", &claim.to_string());
        assert_eq!(keeps(), Ok(false), "kept is true alone");
        claim["spec"]["kept"] = true.into();
        claim["metadata"]["uid"] = "another".into();
        cluster.write("claim.json", &claim.to_string());
        assert!(keeps().is_err(), "another claim of its name says nothing");
        cluster.write("claim.json", "");
        assert!(keeps().is_err(), "a claim gone says nothing");
    }

    #[test]
    fn a_cluster_pool_is_added_unmarked_so_its_runner_is_sent_nothing_and_nothing_asks_its_cluster()
    {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let asked = std::cell::Cell::new(false);
        let link = reached(config.path());
        let refused = Bound::of_a_cluster_pool(config.path(), "team", Some(&link), &|_, _| {
            asked.set(true);
            Ok("pod-uid-1".to_owned())
        })
        .unwrap_err();
        assert!(refused.contains("Only you can mark it"), "{refused}");
        assert!(refused.contains("This is my own"), "{refused}");
        assert!(!asked.get(), "an unmarked pool's cluster is never asked");
    }

    #[test]
    fn a_marked_pool_with_its_claim_vouched_for_now_is_bound_to_the_runner_the_cluster_names() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        let bound = gate(config.path()).unwrap().expect("a cluster pool");
        let (pool, kept) = runners::cluster_runner_for(config.path(), "team")
            .unwrap()
            .unwrap();
        assert_eq!(bound.pool, "team");
        assert_eq!(bound.runner, kept.pinned.device);
        assert_eq!(bound.definition, pool.bound_digest(&kept));
        assert!(bound.image.is_empty() && bound.runner_image.is_empty());
        assert!(bound.on_a_cluster());
        assert_eq!(
            bound.engine,
            format!(
                "cluster {}, context \"team\"",
                &crate::clusterpool::tests::CLUSTER[..8]
            )
        );
    }

    #[test]
    fn a_change_to_anything_a_cluster_runner_is_bound_to_changes_what_is_bound() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let (pool, kept) = runners::cluster_runner_for(config.path(), "team")
            .unwrap()
            .unwrap();
        let was = Bound::of_cluster(&pool, &kept, "pod-uid-1");
        let mut claim = kept.clone();
        claim.claimed.uid = "another".into();
        let mut pod = kept.clone();
        pod.pod = "another".into();
        let mut device = kept.clone();
        device.pinned.device = "another".into();
        let mut key = kept.clone();
        key.pinned.key = LinkKey::generate().unwrap().public();
        for changed in [claim, pod, device, key] {
            assert_ne!(
                Bound::of_cluster(&pool, &changed, "pod-uid-1"),
                was,
                "{changed:?}"
            );
        }
        let other = |context: &str, pin: crate::clusterpool::PoolPin| {
            ClusterPool::new(
                "team",
                Path::new("/home/ada/.kube/config"),
                context,
                "default",
                "ada",
                pin,
            )
            .unwrap()
        };
        let pin = pool.pin().unwrap();
        assert_ne!(
            Bound::of_cluster(&other("elsewhere", pin.clone()), &kept, "pod-uid-1"),
            was
        );
        let moved = crate::clusterpool::PoolPin {
            cluster: "4e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b".into(),
            ..pin.clone()
        };
        assert_ne!(
            Bound::of_cluster(&other("team", moved), &kept, "pod-uid-1"),
            was
        );
        let rolled = crate::clusterpool::PoolPin {
            key: crate::clusterpool::tests::Operator::new().key(),
            ..pin
        };
        assert_ne!(
            Bound::of_cluster(&other("team", rolled), &kept, "pod-uid-1"),
            was
        );
    }

    #[test]
    fn a_vouch_refused_or_unanswered_sends_nothing_and_tells_the_chat_none_of_the_clusters_words() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        let link = reached(config.path());
        let refused = Bound::of_a_cluster_pool(config.path(), "team", Some(&link), &|_, _| {
            Err(NotVouched::Other("kubectl said secret-host:6443".into()))
        })
        .unwrap_err();
        assert!(refused.contains("sent no vault value"), "{refused}");
        assert!(!refused.contains("secret-host"), "{refused}");
    }

    /// A cluster that does not vouch now is not a runner that can't receive (#5077): told apart
    /// by kind, never by the words, which are the same.
    #[test]
    fn an_unanswered_vouch_is_unconfirmed_and_an_unmarked_pool_or_a_refused_statement_is_not_yours()
    {
        use crate::poollogins::NotSent;
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let link = reached(config.path());
        let kind = |vouch: &dyn Fn(&Path, &str) -> Result<String, NotVouched>| {
            Bound::of_a_cluster_pool_kinded(config.path(), "team", Some(&link), vouch).unwrap_err()
        };
        assert!(matches!(
            kind(&|_, _| Ok("pod-uid-1".to_owned())),
            NotSent::NotYours(_)
        ));
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        for unanswered in [
            NotVouched::WaitRanOut("no statement yet".into()),
            NotVouched::Other("the cluster did not answer".into()),
        ] {
            let not = kind(&|_, _| Err(unanswered.clone()));
            assert!(
                matches!(not, NotSent::Unconfirmed(_)),
                "{unanswered}: {not:?}"
            );
        }
        for refused in [
            NotVouched::OperatorKeyChanged {
                pool: "team".into(),
            },
            NotVouched::NotVouched("a statement about another requester".into()),
        ] {
            let not = kind(&|_, _| Err(refused.clone()));
            assert!(matches!(not, NotSent::NotYours(_)), "{refused}: {not:?}");
        }
    }

    /// What the cluster says beside the statement only ever refuses a value, as it is unsigned.
    #[test]
    fn a_stopped_or_no_longer_vouched_runner_is_sent_no_value() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let kubectl = cluster.kubectl();
        let asked = || vouched_now_with(config.path(), &kubectl, "team", runners::now());
        assert_eq!(asked().unwrap(), "pod-uid-1", "vouched and serving");
        let claim_was = std::fs::read_to_string(cluster.dir.path().join("claim.json")).unwrap();
        let change = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut claim: serde_json::Value = serde_json::from_str(&claim_was).unwrap();
            change(&mut claim);
            cluster.write("claim.json", &claim.to_string());
        };
        for said in [
            serde_json::json!({"type": "KeyPublished", "status": "False", "reason": "NotVouched"}),
            serde_json::json!({"type": "KeyPublished", "status": "False", "reason": "Vouched"}),
            serde_json::json!({"type": "KeyPublished", "status": "True", "reason": "Starting"}),
            serde_json::json!({"type": "Ready", "status": "True", "reason": "Vouched"}),
        ] {
            change(&|claim| {
                claim["status"]["conditions"] = serde_json::json!([said]);
            });
            assert!(matches!(asked(), Err(NotVouched::NotVouched(_))), "{said}");
        }
        change(&|claim| {
            claim["spec"]["stopped"] = true.into();
        });
        assert!(matches!(asked(), Err(NotVouched::NotVouched(_))), "claim");
        cluster.write("claim.json", &claim_was);
        assert!(asked().is_ok());
        let pool_was = std::fs::read_to_string(cluster.dir.path().join("pool.json")).unwrap();
        let mut stopped: serde_json::Value = serde_json::from_str(&pool_was).unwrap();
        stopped["spec"] = serde_json::json!({"stopped": true});
        cluster.write("pool.json", &stopped.to_string());
        assert!(matches!(asked(), Err(NotVouched::NotVouched(_))), "pool");
        cluster.write("pool.json", &pool_was);
        // A pod on its way out, or naming no uid, is no runner to send a value to.
        for pod in [
            r#"{"metadata": {}}"#,
            r#"{"metadata": {"uid": "pod-uid-1", "deletionTimestamp": "2026-10-31T00:00:00Z"}}"#,
        ] {
            cluster.write("pod.json", pod);
            assert!(matches!(asked(), Err(NotVouched::NotVouched(_))), "{pod}");
        }
    }

    /// A kept claim's pod made again under its name, with its key, is not what the person allowed.
    #[test]
    fn a_pod_made_again_under_its_name_asks_again() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        let link = reached(config.path());
        let of_pod = |uid: &'static str| {
            Bound::of_a_cluster_pool(config.path(), "team", Some(&link), &move |_, _| {
                Ok(uid.to_owned())
            })
            .unwrap()
            .unwrap()
        };
        let opt_ins = crate::poollogins::OptIns::default();
        opt_ins.allow("devops", "site", "shop", of_pod("pod-uid-1"));
        assert_eq!(
            opt_ins.standing("devops", "site", &of_pod("pod-uid-1")),
            crate::poollogins::Standing::Allowed
        );
        assert_eq!(
            opt_ins.standing("devops", "site", &of_pod("pod-uid-2")),
            crate::poollogins::Standing::Changed
        );
    }

    /// A link is checked against the runner it was made for, under whatever name.
    #[test]
    fn a_link_made_for_a_runner_no_longer_kept_is_refused_before_it_connects() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let kubectl = cluster.kubectl();
        let now = runners::now();
        let link = reached(config.path());
        before_cluster_link_to(config.path(), &kubectl, "team", &link, now).unwrap();
        let earlier = format!("team/team@{}", "ab".repeat(32));
        let refused =
            before_cluster_link_to(config.path(), &kubectl, "team", &earlier, now).unwrap_err();
        assert!(refused.to_string().contains("no longer keeps"), "{refused}");
    }

    /// The operator's pod `pod` answers a try at `address`, as the Pool's status says it.
    fn answers_a_try(cluster: &FakeCluster, pod: &str, address: Option<&str>) {
        let pool = std::fs::read_to_string(cluster.path("pool.json")).unwrap();
        let mut pool: serde_json::Value = serde_json::from_str(&pool).unwrap();
        pool["status"]["networkTry"] = serde_json::json!({"pod": pod, "address": address});
        cluster.write("pool.json", &pool.to_string());
    }

    /// What the pool `team`'s kept answer says now.
    fn network(config: &Path) -> crate::networktry::Said {
        let pools = runners::cluster_pools(config).unwrap();
        let team = pools.iter().find(|pool| pool.name() == "team").unwrap();
        crate::networktry::said_of(config, team)
    }

    fn tries(cluster: &FakeCluster) -> usize {
        cluster.calls().matches("--network-try").count()
    }

    /// **At a link the pool's own runner tries the network once**, at the operator pod its Pool
    /// names, and what it found is kept; another operator pod drops the answer and is tried.
    #[test]
    fn a_runner_tries_the_network_at_its_link_and_again_for_another_operator_pod() {
        use crate::networktry::Answer;
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let kubectl = cluster.kubectl();
        let link = || crate::networktry::at_a_link(config.path(), &kubectl, "team").unwrap();
        assert_eq!(network(config.path()), crate::networktry::Said::not_yet());

        answers_a_try(&cluster, "pod-a", Some("10.244.0.7"));
        cluster.write("tried.txt", ENFORCED);
        link();
        assert_eq!(network(config.path()).answer, Answer::Enforced);
        assert!(
            cluster.calls().contains("bridge --network-try 10.244.0.7"),
            "{}",
            cluster.calls()
        );
        link();
        assert_eq!(tries(&cluster), 1, "the answer still counts");

        // Pool setup reads the Pool, and finds another pod answers there now.
        answers_a_try(&cluster, "pod-b", Some("10.244.0.8"));
        assert_eq!(
            pin_now(config.path(), &kubectl, "team", runners::now()),
            PinNow::Holds
        );
        assert_eq!(network(config.path()).answer, Answer::NotChecked);
        cluster.write(
            "tried.txt",
            "{\"rounds\":[[true,true,true],[true,true,true]]}\n",
        );
        link();
        assert_eq!(tries(&cluster), 2);
        assert_eq!(network(config.path()).answer, Answer::NotEnforced);

        runners::forget_pool(config.path(), "team").unwrap();
        assert!(
            !crate::machine::dir(config.path())
                .join(crate::networktry::FILE)
                .exists(),
            "the answer goes with its pool"
        );
    }

    /// An operator older than the try, or at an address it tells nothing at, runs nothing on the
    /// runner; a runner that doesn't know the command, or prints anything else, is not checked.
    #[test]
    fn what_a_try_cannot_tell_is_not_checked() {
        use crate::networktry::Answer;
        let tried = |names: Option<Option<&str>>, printed: Option<&str>| {
            let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
            added(config.path(), &cluster);
            if let Some(address) = names {
                answers_a_try(&cluster, "pod-a", address);
            }
            if let Some(printed) = printed {
                cluster.write("tried.txt", printed);
            }
            crate::networktry::again(config.path(), &cluster.kubectl(), "team").unwrap();
            let said = network(config.path());
            assert_eq!(said.answer, Answer::NotChecked, "{said:?}");
            (tries(&cluster), said.more)
        };
        let (ran, more) = tried(None, None);
        assert_eq!(ran, 0);
        assert!(more.contains("older than this check"), "{more}");
        let (ran, more) = tried(Some(None), None);
        assert_eq!(ran, 0);
        assert!(more.contains("can't use"), "{more}");
        for printed in [None, Some("{\"rounds\":[[false,false,false]]}"), Some("?")] {
            let (ran, more) = tried(Some(Some("10.244.0.7")), printed);
            assert_eq!(ran, 1);
            assert!(more.contains("no clear answer"), "{more}");
        }
        // One connection lost on its way looks the same as one a policy stopped, once.
        let (ran, more) = tried(Some(Some("10.244.0.7")), Some(ONE_ROUND));
        assert_eq!(ran, 1);
        assert!(more.contains("no clear answer"), "{more}");
        // An address outside the ranges the operator names is not tried, whoever wrote it.
        for address in ["8.8.8.8", "100.64.0.7", "169.254.169.254", "2001:db8::7"] {
            let (ran, more) = tried(Some(Some(address)), Some(ENFORCED));
            assert_eq!(ran, 0, "{address}");
            assert!(more.contains("can't use"), "{more}");
        }
    }

    /// A pool whose program the person was never asked about goes on linking, and its runner isn't
    /// had to try the network: nothing but the kubeconfig is read until they say yes.
    #[test]
    fn a_try_starts_no_sign_in_program_the_person_has_not_said_yes_to() {
        use crate::networktry::{self, Answer};
        let (config, cluster) = a_pool_that_tries();
        let plugin = cluster.kubectl().program().display().to_string();
        let context = serde_json::json!({"users": [{"name": "ada", "user": {"exec": {
            "command": plugin
        }}}]})
        .to_string();
        cluster.write("minify.json", &signing_in("ada", &context));
        let kubectl = cluster.kubectl();
        let before = cluster.calls().lines().count();

        let pressed = networktry::again(config.path(), &kubectl, "team").unwrap_err();
        assert!(pressed.contains("haven't said purlis may run"), "{pressed}");
        let linked = networktry::at_a_link(config.path(), &kubectl, "team").unwrap_err();
        assert!(linked.contains("haven't said purlis may run"), "{linked}");
        let calls = cluster.calls();
        assert!(
            calls
                .lines()
                .skip(before)
                .all(|run| run.contains("config view")),
            "{calls}"
        );
        // Why is said, and a read of the Pool leaves it: it is about no operator pod.
        let unasked = || {
            let said = network(config.path());
            assert_eq!(said.answer, Answer::NotChecked);
            assert!(
                said.more.contains("haven't said purlis may run"),
                "{said:?}"
            );
        };
        unasked();
        pin_now(config.path(), &kubectl, "team", runners::now());
        unasked();
        // And no yes is kept for them.
        assert!(
            !crate::machine::dir(config.path())
                .join(crate::poolsetup::signin::FILE)
                .exists()
        );
        // An answer that counts stays as it is.
        let ours = reached(config.path());
        answered(config.path(), "enforced", runners::now(), &ours);
        networktry::at_a_link(config.path(), &kubectl, "team").unwrap_err();
        assert_eq!(network(config.path()).answer, Answer::Enforced);
        answered(config.path(), "unasked", runners::now(), &ours);

        let copy = runners::kubeconfig_kept_at(config.path(), "team");
        say_yes_in(config.path(), &cluster, &copy);
        networktry::at_a_link(config.path(), &kubectl, "team").unwrap();
        assert_eq!(network(config.path()).answer, Answer::Enforced);
    }

    /// The yes given as a pool is made holds for the pool's own copy, so its runner tries at its
    /// link with nobody asked again.
    #[test]
    fn a_pool_made_after_a_yes_tries_at_its_link() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let plugin = cluster.kubectl().program().display().to_string();
        let context = serde_json::json!({"users": [{"name": "ada", "user": {"exec": {
            "command": plugin
        }}}]})
        .to_string();
        cluster.write("context.yaml", &context);
        cluster.write("minify.json", &signing_in("ada", &context));
        say_yes(config.path(), &cluster);
        added(config.path(), &cluster);
        let copy = runners::kubeconfig_kept_at(config.path(), "team");
        let copy = std::fs::read_to_string(copy).unwrap();
        cluster.write("minify.json", &signing_in("ada", &copy));
        answers_a_try(&cluster, "pod-a", Some("10.244.0.7"));
        cluster.write("tried.txt", ENFORCED);

        crate::networktry::at_a_link(config.path(), &cluster.kubectl(), "team").unwrap();

        assert_eq!(tries(&cluster), 1);
        assert_eq!(
            network(config.path()).answer,
            crate::networktry::Answer::Enforced
        );
    }

    const ONE_ROUND: &str = "{\"rounds\":[[true,false,true]]}\n";
    const ENFORCED: &str = "{\"rounds\":[[true,false,true],[true,false,true]]}\n";

    /// The file holds `text` for this machine's network answers.
    fn holds_answers(config: &Path, text: &str) {
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
            .and_then(|folder| folder.replace_file(crate::networktry::FILE, text.as_bytes()))
            .unwrap();
    }

    /// The pool `team`'s kept answer is `found`, by `runner` at `at`, about the operator `pod-a`.
    fn answered(config: &Path, found: &str, at: u64, runner: &str) {
        let answers = serde_json::json!({"version": 1, "pools": {"team": {
            "found": found, "at": at, "cluster": crate::clusterpool::tests::CLUSTER,
            "operator": "pod-a", "runner": runner,
        }}});
        holds_answers(config, &answers.to_string());
    }

    /// `team` added, with an operator pod that answers a try and a runner that finds it enforced.
    fn a_pool_that_tries() -> (tempfile::TempDir, FakeCluster) {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        answers_a_try(&cluster, "pod-a", Some("10.244.0.7"));
        cluster.write("tried.txt", ENFORCED);
        (config, cluster)
    }

    /// A clock set back leaves an answer from the future: it doesn't count, and the line says to
    /// press Check again, which tries.
    #[test]
    fn check_again_tries_after_the_clock_was_set_back() {
        use crate::networktry::Answer;
        let (config, cluster) = a_pool_that_tries();
        let ahead = runners::now() + 3600;
        answered(config.path(), "enforced", ahead, &reached(config.path()));
        let said = network(config.path());
        assert_eq!(said.answer, Answer::NotChecked);
        assert!(said.more.contains("Press Check again"), "{}", said.more);

        crate::networktry::again(config.path(), &cluster.kubectl(), "team").unwrap();

        assert_eq!(tries(&cluster), 1);
        assert_eq!(network(config.path()).answer, Answer::Enforced);
    }

    /// A runner that hasn't tried does at its link, though the answer still counts, and once.
    #[test]
    fn a_new_runner_tries_at_its_link_once() {
        let (config, cluster) = a_pool_that_tries();
        let kubectl = cluster.kubectl();
        let link = || crate::networktry::at_a_link(config.path(), &kubectl, "team").unwrap();
        answered(config.path(), "enforced", runners::now(), "team/earlier@ab");
        link();
        assert_eq!(tries(&cluster), 1);
        // The pool's other runner answered since: each has tried.
        answered(config.path(), "enforced", runners::now(), "team/earlier@ab");
        link();
        assert_eq!(tries(&cluster), 1);
    }

    /// A try that told nothing doesn't stand for a day: the next runner tries, though it has
    /// before, and so does the same one after a while.
    #[test]
    fn an_unclear_try_is_made_again_by_the_next_runner_or_after_a_while() {
        let (config, cluster) = a_pool_that_tries();
        let kubectl = cluster.kubectl();
        let link = || crate::networktry::at_a_link(config.path(), &kubectl, "team").unwrap();
        let ours = reached(config.path());
        answered(config.path(), "unclear", runners::now() - 60, &ours);
        link();
        assert_eq!(tries(&cluster), 0, "it tried a minute ago");
        answered(config.path(), "unclear", runners::now() - 660, &ours);
        link();
        assert_eq!(tries(&cluster), 1);
        answered(config.path(), "unclear", runners::now(), "team/earlier@ab");
        link();
        assert_eq!(tries(&cluster), 2);
    }

    /// A runner whose purlis is from before the try is said to be, and the next one tries.
    #[test]
    fn an_older_runner_is_said_to_be_and_the_next_one_tries() {
        use crate::networktry::Answer;
        let (config, cluster) = a_pool_that_tries();
        std::fs::remove_file(cluster.path("tried.txt")).unwrap();
        cluster.write(
            "tried.said",
            "error: unexpected argument '--network-try' found\n",
        );
        crate::networktry::again(config.path(), &cluster.kubectl(), "team").unwrap();
        let said = network(config.path());
        assert_eq!(said.answer, Answer::NotChecked);
        assert!(
            said.more.contains("runner is older than this check"),
            "{}",
            said.more
        );
        assert!(!said.more.contains("Check again"), "{}", said.more);

        std::fs::remove_file(cluster.path("tried.said")).unwrap();
        cluster.write("tried.txt", ENFORCED);
        answered(
            config.path(),
            "older-runner",
            runners::now(),
            "team/earlier@ab",
        );
        crate::networktry::at_a_link(config.path(), &cluster.kubectl(), "team").unwrap();
        assert_eq!(network(config.path()).answer, Answer::Enforced);
    }

    /// A file that isn't as purlis writes it holds no answer, and the next try writes it whole.
    #[test]
    fn a_damaged_file_of_answers_reads_as_none_and_is_written_whole() {
        use crate::networktry::Answer;
        for damaged in [
            "{",
            "",
            "{\"version\":2,\"pools\":{}}",
            "{\"version\":1,\"pools\":{\"team\":{\"found\":\"enforced\"}}}",
        ] {
            let (config, cluster) = a_pool_that_tries();
            holds_answers(config.path(), damaged);
            assert_eq!(
                network(config.path()),
                crate::networktry::Said::not_yet(),
                "{damaged}"
            );
            crate::networktry::at_a_link(config.path(), &cluster.kubectl(), "team").unwrap();
            assert_eq!(tries(&cluster), 1, "{damaged}");
            assert_eq!(network(config.path()).answer, Answer::Enforced, "{damaged}");
        }
    }

    /// What kubectl or the runner says of a try that failed is logged short and on one line.
    #[test]
    fn a_failed_trys_words_are_logged_short() {
        #[derive(Clone, Default)]
        struct Log(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Log {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (config, cluster) = a_pool_that_tries();
        std::fs::remove_file(cluster.path("tried.txt")).unwrap();
        cluster.write("tried.said", &"many words\n".repeat(200));
        let log = Log::default();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer({
                let log = log.clone();
                move || log.clone()
            })
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            crate::networktry::again(config.path(), &cluster.kubectl(), "team").unwrap();
        });
        let written = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        let said: Vec<_> = written
            .lines()
            .filter(|line| line.contains("could not try the network"))
            .collect();
        assert_eq!(said.len(), 1, "{written}");
        assert!(said[0].contains("many words"), "{written}");
        assert!(written.matches("many words").count() < 20, "{written}");
    }

    #[test]
    fn a_mark_taken_back_or_a_runner_changed_while_the_cluster_was_asked_sends_nothing() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        let link = reached(config.path());
        let refused =
            Bound::of_a_cluster_pool(config.path(), "team", Some(&link), &|config, name| {
                runners::set_cluster_owned(config, name, false).unwrap();
                Ok("pod-uid-1".to_owned())
            })
            .unwrap_err();
        assert!(refused.contains("not marked"), "{refused}");

        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        Bound::of_a_cluster_pool(config.path(), "team", Some(&link), &|config, name| {
            remove_cluster(config, None, name, None, None).unwrap();
            Ok("pod-uid-1".to_owned())
        })
        .unwrap_err();
    }

    #[test]
    fn a_link_to_any_runner_but_the_one_kept_now_is_refused() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        let link = reached(config.path());
        assert!(Bound::of_a_cluster_pool(config.path(), "team", Some(&link), &vouches).is_ok());
        // Under the pool's name and the runner's, a link pinned to another key is another runner.
        let earlier = format!("team/team@{}", "ab".repeat(32));
        for other in ["team/team", "team/other", "other/team", "team", &earlier] {
            Bound::of_a_cluster_pool(config.path(), "team", Some(other), &vouches).unwrap_err();
        }
        Bound::of_a_cluster_pool(config.path(), "team", None, &vouches).unwrap_err();
    }

    #[test]
    fn a_marked_runner_a_chat_ran_on_without_the_sandbox_is_sent_nothing() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        crate::runnertaint::mark_pool(
            config.path(),
            "team",
            &crate::runnertaint::Marked::now(crate::runnertaint::Cause::Ran, None),
        )
        .unwrap();
        let refused = gate(config.path()).unwrap_err();
        assert!(refused.contains("without the sandbox"), "{refused}");
    }

    #[test]
    fn a_name_no_cluster_pool_has_is_left_to_the_docker_pools() {
        let config = tempfile::tempdir().unwrap();
        assert_eq!(
            Bound::of_a_cluster_pool(config.path(), "team", None, &vouches),
            Ok(None)
        );
    }

    #[test]
    fn a_claim_being_deleted_vouches_for_nothing_though_its_statement_is_still_there() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let at = cluster.dir.path().join("claim.json");
        let mut claim: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&at).unwrap()).unwrap();
        claim["metadata"]["deletionTimestamp"] = "2026-10-30T12:00:00Z".into();
        std::fs::write(&at, claim.to_string()).unwrap();
        assert!(matches!(
            before_cluster_link(config.path(), &cluster.kubectl(), "team", runners::now()),
            Err(NotVouched::NotVouched(_))
        ));
    }

    #[test]
    fn the_mark_is_the_persons_row_key_true_alone_and_a_new_add_starts_without_it() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        assert!(file(config.path())["pools"][0].get("owned").is_none());
        runners::set_cluster_owned(config.path(), "team", true).unwrap();
        assert_eq!(file(config.path())["pools"][0]["owned"], true);
        assert!(runners::cluster_pools(config.path()).unwrap()[0].owned());
        // A key roll keeps it: the pool is the same one.
        let pool = &runners::cluster_pools(config.path()).unwrap()[0];
        let rolled = crate::clusterpool::PoolPin {
            key: crate::clusterpool::tests::Operator::new().key(),
            ..pool.pin().unwrap()
        };
        runners::keep_cluster_pin(config.path(), "team", &rolled).unwrap();
        assert!(runners::cluster_pools(config.path()).unwrap()[0].owned());

        runners::set_cluster_owned(config.path(), "team", false).unwrap();
        assert!(file(config.path())["pools"][0].get("owned").is_none());
        runners::set_cluster_owned(config.path(), "nobody", true).unwrap_err();

        let mut spelled = file(config.path());
        spelled["pools"][0]["owned"] = false.into();
        std::fs::write(
            crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE),
            spelled.to_string(),
        )
        .unwrap();
        runners::cluster_pools(config.path()).unwrap_err();
    }

    /// `mintInCluster` is `true` alone (#4204): spelled any other way, the file is refused.
    #[test]
    fn a_mint_opt_in_spelled_any_other_way_refuses_the_file() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let at = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
        for spelled in [serde_json::json!(false), serde_json::json!("true")] {
            let mut file = file(config.path());
            let kept = file.clone();
            file["pools"][0]["mintInCluster"] = spelled;
            std::fs::write(&at, file.to_string()).unwrap();
            runners::cluster_pools(config.path()).unwrap_err();
            std::fs::write(&at, kept.to_string()).unwrap();
        }
    }

    #[test]
    fn a_chat_with_no_sandbox_on_a_cluster_runner_is_kept_across_a_restart_until_its_claim_goes() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        assert!(!crate::runnertaint::pool_ran_unsandboxed(
            config.path(),
            "team"
        ));
        crate::runnertaint::mark_pool(
            config.path(),
            "team",
            &crate::runnertaint::Marked::now(crate::runnertaint::Cause::Ran, None),
        )
        .unwrap();
        assert!(crate::runnertaint::pool_ran_unsandboxed(
            config.path(),
            "team"
        ));
    }

    #[test]
    fn a_kubectl_that_does_not_answer_is_ended_and_refused_in_its_time() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let kubectl = dir.path().join("kubectl");
        std::fs::write(&kubectl, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&kubectl, std::fs::Permissions::from_mode(0o755)).unwrap();
        let began = std::time::Instant::now();
        let refused = crate::clusterpool::Kubectl::at(&kubectl)
            .within(Duration::from_millis(200))
            .run(&["get".to_owned()], None, 1024);
        assert!(matches!(refused, Err(NotVouched::Other(_))));
        assert!(began.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_removal_unpairs_before_it_locks_so_a_link_that_keeps_a_moved_pin_finishes() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        let next = crate::clusterpool::tests::Operator::new();
        cluster.rolls_to(&next, runners::now() + 24 * 3600);
        let claim = claim_name(OURS, "team");
        cluster.vouch_signed("ada", &claim, &claim, cluster.runner.key, Some(&next));
        // The unpairing's link checks first, as the connector does, and keeps the moved pin.
        let kubectl = cluster.kubectl();
        let unpair = |_: &ClusterPool, _: &runners::ClusterKept| {
            before_cluster_link(config.path(), &kubectl, "team", runners::now())
                .map_err(|why| why.to_string())?;
            let kept = runners::cluster_pools(config.path()).map_err(|why| why.to_string())?;
            assert_eq!(
                kept[0].pin().unwrap().key,
                next.key(),
                "the moved pin was kept"
            );
            Ok(())
        };
        let left = remove_cluster(
            config.path(),
            Some(&kubectl),
            "team",
            Some(OURS),
            Some(&unpair),
        )
        .unwrap();
        assert_eq!(left, None);
        assert!(runners::pool_names(config.path()).unwrap().is_empty());
        assert!(deleted(&cluster));
    }

    #[test]
    fn a_pool_whose_cluster_cannot_be_reached_is_forgotten_here_and_says_what_is_left() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        // No kubectl on this machine any more.
        let left = remove_cluster(config.path(), None, "team", Some(OURS), None)
            .unwrap()
            .expect("it says what may be left");
        assert!(
            left.contains("kubectl delete claims.runners.purlis.dev"),
            "{left}"
        );
        assert!(runners::pool_names(config.path()).unwrap().is_empty());
        assert!(!runners::kubeconfig_kept_at(config.path(), "team").exists());

        // The cluster not answering as purlis reads it.
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        cluster.write("claim.json", "the cluster is not there");
        let left = remove_cluster(
            config.path(),
            Some(&cluster.kubectl()),
            "team",
            Some(OURS),
            None,
        )
        .unwrap()
        .expect("it says what may be left");
        assert!(left.contains(&claim_name(OURS, "team")), "{left}");
        assert!(runners::pool_names(config.path()).unwrap().is_empty());
        assert!(!deleted(&cluster));
    }

    #[test]
    fn a_claim_is_deleted_only_where_it_is_the_one_this_desktop_made() {
        // Kept with another uid than the cluster's claim of that name: left alone.
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        cluster.write(
            "claim.json",
            &serde_json::json!({"metadata": {"uid": "99999999-9999-4999-8999-999999999999"}})
                .to_string(),
        );
        let left = remove_cluster(
            config.path(),
            Some(&cluster.kubectl()),
            "team",
            Some(OURS),
            None,
        )
        .unwrap();
        assert!(left.is_some_and(|left| left.contains("not the claim this desktop made")));
        assert!(!deleted(&cluster));

        // An add that stopped before its runner was kept: the claim marked as this desktop's,
        // asked for by who the kubeconfig is, is deleted; another desktop's is not.
        for (device, deletes) in [(OURS, true), ("01JB0THERDESKT0P0000000000", false)] {
            let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
            let pool = team(&cluster)
                .kept_at(&runners::kubeconfig_kept_at(config.path(), "team"))
                .holding(vec![cluster.kubectl().real_program().unwrap()])
                .unwrap();
            runners::record_cluster_pool_locked(
                config.path(),
                &pool,
                &runners::lock(config.path()),
            )
            .unwrap();
            runners::keep_kubeconfig(config.path(), "team", "{}").unwrap();
            let claim = claim_name(device, "team");
            cluster.vouch("ada", &claim, &claim, cluster.runner.key);
            let left = remove_cluster(
                config.path(),
                Some(&cluster.kubectl()),
                "team",
                Some(device),
                None,
            )
            .unwrap();
            assert_eq!(deleted(&cluster), deletes, "{device}: {left:?}");
            assert_eq!(left.is_none(), deletes, "{device}: {left:?}");
            assert!(runners::pool_names(config.path()).unwrap().is_empty());
        }
    }

    #[test]
    fn a_claims_name_is_its_desktops_device_ids_however_the_config_home_is_found() {
        assert_eq!(
            claim_name(OURS, "team"),
            claim_name(&OURS.to_lowercase(), "team")
        );
        assert_ne!(
            claim_name(OURS, "team"),
            claim_name("01JB0THERDESKT0P0000000000", "team")
        );
        assert!(claim_name(OURS, &"t".repeat(40)).len() <= 63);
    }

    #[test]
    fn a_plugin_where_others_may_write_refuses_the_add_and_one_held_is_kept_with_the_pool() {
        use std::os::unix::fs::PermissionsExt;
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let open = tempfile::tempdir().unwrap();
        let plugin = open.path().join("auth-plugin");
        std::fs::write(&plugin, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&plugin, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(open.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        let naming = |plugin: &Path| {
            serde_json::json!({"apiVersion": "v1", "kind": "Config", "users": [
                {"name": "ada", "user": {"exec": {"command": plugin.display().to_string()}}}
            ]})
            .to_string()
        };
        cluster.write("context.yaml", &naming(&plugin));
        cluster.write("minify.json", &signing_in("ada", &naming(&plugin)));
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        let why = add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap_err();
        assert!(
            why.to_string().contains("can be written by everyone"),
            "{why}"
        );
        assert!(runners::pool_names(config.path()).unwrap().is_empty());
        assert!(!cluster.calls().contains("create --filename"));

        std::fs::set_permissions(open.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        say_yes(config.path(), &cluster);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let held = runners::cluster_holds(config.path());
        assert!(held.contains(&plugin), "as named: {held:?}");
        assert!(held.contains(&plugin.canonicalize().unwrap()), "{held:?}");
        assert!(
            held.contains(&cluster.kubectl().real_program().unwrap()),
            "{held:?}"
        );
    }

    #[test]
    fn a_plugin_named_by_its_bare_name_is_kept_in_the_pools_copy_by_the_path_it_was_found_at() {
        use std::os::unix::fs::PermissionsExt;
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        // Found on the PATH its runs are given: the folder kubectl is in.
        let plugin = cluster.dir.path().join("bin").join("auth-plugin");
        std::fs::write(&plugin, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&plugin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let context = serde_json::json!({"apiVersion": "v1", "kind": "Config", "users": [
            {"name": "ada", "user": {"exec": {"command": "auth-plugin", "args": ["token"]}}}
        ]})
        .to_string();
        cluster.write("context.yaml", &context);
        cluster.write("minify.json", &signing_in("ada", &context));
        say_yes(config.path(), &cluster);
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let kept: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(runners::kubeconfig_kept_at(config.path(), "team")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            kept.pointer("/users/0/user/exec/command"),
            Some(&serde_json::json!(plugin.display().to_string())),
            "{kept}"
        );
        assert_eq!(
            kept.pointer("/users/0/user/exec/args"),
            Some(&serde_json::json!(["token"]))
        );
    }

    /// `context`, as `kubectl config view --minify` shows it, in `namespace`.
    fn signing_in(namespace: &str, context: &str) -> String {
        let mut view: serde_json::Value = serde_json::from_str(context).unwrap();
        view["contexts"] =
            serde_json::json!([{"name": "team", "context": {"namespace": namespace}}]);
        view.to_string()
    }

    /// What the context `team` of the person's own kubeconfig signs in with, as the fake cluster's
    /// kubectl shows it now.
    fn signs_in(cluster: &FakeCluster, kubeconfig: &Path) -> crate::poolsetup::signin::SignsIn {
        let kubectl = cluster.kubectl();
        let wanted = crate::poolsetup::cluster::wanted_by(&kubectl, "team")
            .unwrap()
            .unwrap();
        crate::poolsetup::signin::SignsIn {
            kubeconfig: kubeconfig.to_path_buf(),
            context: "team".into(),
            program: kubectl.plugin_at(&wanted.command).unwrap(),
            wanted,
        }
    }

    /// The person says yes to it.
    fn say_yes(config: &Path, cluster: &FakeCluster) {
        say_yes_in(config, cluster, Path::new("/home/ada/.kube/config"));
    }

    fn say_yes_in(config: &Path, cluster: &FakeCluster, kubeconfig: &Path) {
        use crate::poolsetup::signin;
        let signs_in = signs_in(cluster, kubeconfig);
        let id = signin::asked(config, &signs_in).unwrap().unwrap().id;
        signin::confirm(config, &signs_in, signin::Yes::Shown(&id)).unwrap();
    }

    /// A context whose program the person hasn't said yes to starts nothing on the cluster, whoever
    /// asks for the add; once they have, the pool's own copy isn't asked about again.
    #[test]
    fn a_pool_is_added_only_once_the_person_said_yes_to_the_program_its_context_signs_in_with() {
        use std::os::unix::fs::PermissionsExt;
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let plugin = cluster.dir.path().join("bin").join("auth-plugin");
        std::fs::write(&plugin, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&plugin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let ca = config.path().join("ca.pem");
        std::fs::write(&ca, "ABC").unwrap();
        let naming = |arg: &str| {
            serde_json::json!({"apiVersion": "v1", "kind": "Config",
                "clusters": [{"name": "c", "cluster": {
                    "server": "https://10.0.0.1", "certificate-authority": ca.display().to_string(),
                    "extensions": [{"name": crate::poolsetup::plugin::EXEC_EXTENSION,
                        "extension": {"audience": "team"}}]
                }}],
                "users": [{"name": "ada", "user": {"exec": {
                    "command": "auth-plugin", "args": [arg], "provideClusterInfo": true
                }}}]
            })
        };
        // As kubectl flattens it: the certificate itself, in place of its file.
        let flattened = |arg: &str| {
            let mut kept = naming(arg);
            let reached = kept["clusters"][0]["cluster"].as_object_mut().unwrap();
            reached.remove("certificate-authority");
            reached.insert("certificate-authority-data".into(), "QUJD".into());
            kept.to_string()
        };
        cluster.write("context.yaml", &flattened("token"));
        cluster.write(
            "minify.json",
            &signing_in("ada", &naming("token").to_string()),
        );
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        let add = || {
            add_cluster(
                config.path(),
                &cluster.kubectl(),
                &team(&cluster),
                Some(&cluster.pin().key.spelled()),
                &desktop(),
                Duration::ZERO,
            )
        };

        let why = add().unwrap_err().to_string();
        assert!(why.contains("haven't said purlis may run"), "{why}");
        let calls = cluster.calls();
        assert!(
            calls.lines().all(|run| run.contains("config view")),
            "{calls}"
        );
        assert!(runners::pool_names(config.path()).unwrap().is_empty());

        // A yes to what the file said before it changed is no yes to what would be kept.
        say_yes(config.path(), &cluster);
        let copy = runners::kubeconfig_kept_at(config.path(), "team");
        let refused = |kept: String, what: &str| {
            cluster.write("context.yaml", &kept);
            let why = add().unwrap_err().to_string();
            assert!(why.contains("changed since"), "{what}: {why}");
            assert!(runners::pool_names(config.path()).unwrap().is_empty());
            assert!(!copy.exists(), "{what}");
        };
        refused(flattened("another"), "an argument");
        let changed = |at: &str, to: &str| {
            let mut kept: serde_json::Value = serde_json::from_str(&flattened("token")).unwrap();
            *kept.pointer_mut(at).unwrap() = to.into();
            kept.to_string()
        };
        // Another program, which is there and nobody else can change.
        let other = cluster.kubectl().program().display().to_string();
        refused(changed("/users/0/user/exec/command", &other), "the program");
        let data = "/clusters/0/cluster/certificate-authority-data";
        refused(changed(data, "QUJE"), "the certificate");
        let server = "/clusters/0/cluster/server";
        refused(changed(server, "https://10.0.0.2"), "the server");
        let audience = "/clusters/0/cluster/extensions/0/extension/audience";
        refused(changed(audience, "another"), "what the program is handed");

        cluster.write("context.yaml", &flattened("token"));
        add().unwrap();
        // The copy, as kubectl shows it: its program by its whole path, and no certificate file.
        let kept = std::fs::read_to_string(&copy).unwrap();
        cluster.write("minify.json", &signing_in("ada", &kept));
        assert!(crate::poolsetup::signin::confirmed(
            config.path(),
            &signs_in(&cluster, &copy)
        ));
    }

    /// Another context of a pool already made is asked about too, before its cluster is reached.
    #[test]
    fn a_pool_is_given_a_context_only_once_the_person_said_yes_to_its_program() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added_and_a_second_runner(config.path(), &cluster);
        let was = file(config.path());
        let plugin = cluster.kubectl().program().display().to_string();
        let context = serde_json::json!({"users": [{"name": "ada", "user": {"exec": {
            "command": plugin
        }}}]})
        .to_string();
        cluster.write("context.yaml", &context);
        cluster.write("minify.json", &signing_in("ada", &context));
        let kubeconfig = Path::new("/home/ada/new.yaml");
        let reach = || {
            reach_cluster_by(
                config.path(),
                &cluster.kubectl(),
                "team",
                kubeconfig,
                "team",
            )
        };
        let before = cluster.calls().lines().count();

        let why = reach().unwrap_err().to_string();
        assert!(why.contains("haven't said purlis may run"), "{why}");
        let calls = cluster.calls();
        assert!(
            calls
                .lines()
                .skip(before)
                .all(|run| run.contains("config view")),
            "{calls}"
        );
        assert_eq!(file(config.path()), was);

        say_yes_in(config.path(), &cluster, kubeconfig);
        reach().unwrap();
        let copy = runners::kubeconfig_kept_at(config.path(), "team");
        assert!(crate::poolsetup::signin::confirmed(
            config.path(),
            &signs_in(&cluster, &copy)
        ));
    }

    /// The old way to sign in is refused by the add itself, whoever asks for it.
    #[test]
    fn a_context_that_signs_in_the_old_way_is_never_added() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        cluster.write(
            "context.yaml",
            &serde_json::json!({"users": [{"name": "ada", "user": {"auth-provider": {
                "name": "gcp", "config": {"cmd-path": "/opt/gcloud"}
            }}}]})
            .to_string(),
        );
        let why = add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap_err()
        .to_string();
        assert!(why.contains("old way to sign in"), "{why}");
        let calls = cluster.calls();
        assert!(
            calls.lines().all(|run| run.contains("config view")),
            "{calls}"
        );
        assert!(!runners::kubeconfig_kept_at(config.path(), "team").exists());
    }

    /// A pool made before the person was asked goes on linking: only its setup and settings ask.
    #[test]
    fn a_pool_whose_program_was_never_said_yes_to_still_links() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added_and_a_second_runner(config.path(), &cluster);
        cluster.write("paired.txt", &crate::runnerlink::to_line(&cluster.runner));
        let plugin = cluster.dir.path().join("bin").join("kubectl");
        cluster.write(
            "minify.json",
            &signing_in(
                "ada",
                &serde_json::json!({"users": [{"name": "ada", "user": {"exec": {
                    "command": plugin.display().to_string()
                }}}]})
                .to_string(),
            ),
        );
        let copy = runners::kubeconfig_kept_at(config.path(), "team");
        assert!(!crate::poolsetup::signin::confirmed(
            config.path(),
            &signs_in(&cluster, &copy)
        ));
        before_cluster_link(config.path(), &cluster.kubectl(), "team", runners::now()).unwrap();
    }

    #[test]
    fn a_removal_says_at_once_that_an_add_of_the_pool_is_under_way() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        added(config.path(), &cluster);
        // An add of it under way holds this until it ends, up to an hour on.
        let under_way = adding(config.path(), "team");
        let (done, finished) = std::sync::mpsc::channel();
        let (root, kubectl) = (config.path().to_path_buf(), cluster.kubectl());
        std::thread::spawn(move || {
            let left = remove_cluster(&root, Some(&kubectl), "team", Some(OURS), None);
            done.send(left).unwrap();
        });
        let said = finished
            .recv_timeout(Duration::from_secs(30))
            .expect("the removal waited for the add")
            .unwrap_err()
            .to_string();
        assert!(said.contains("still being added"), "{said}");
        assert!(!deleted(&cluster), "{}", cluster.calls());
        assert_eq!(runners::pool_names(config.path()).unwrap().len(), 1);

        drop(under_way);
        let left = remove_cluster(
            config.path(),
            Some(&cluster.kubectl()),
            "team",
            Some(OURS),
            None,
        );
        assert_eq!(left.unwrap(), None);
        assert!(runners::pool_names(config.path()).unwrap().is_empty());
    }

    #[test]
    fn a_removal_that_cannot_tell_which_claim_is_its_own_says_what_may_be_left() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let pool = team(&cluster)
            .kept_at(&runners::kubeconfig_kept_at(config.path(), "team"))
            .holding(vec![cluster.kubectl().real_program().unwrap()])
            .unwrap();
        runners::record_cluster_pool_locked(config.path(), &pool, &runners::lock(config.path()))
            .unwrap();
        let left = remove_cluster(config.path(), Some(&cluster.kubectl()), "team", None, None)
            .unwrap()
            .expect("it says what may be left");
        assert!(
            left.contains("kubectl get claims.runners.purlis.dev"),
            "{left}"
        );
        assert!(runners::pool_names(config.path()).unwrap().is_empty());
        assert!(!deleted(&cluster));
    }

    #[test]
    fn a_program_whose_package_would_be_the_home_or_above_it_refuses_the_add() {
        let home = Path::new("/home/ada");
        for wide in ["/home/ada/plugin", "/home/plugin", "/plugin"] {
            let why = package_holdable(Path::new(wide), Some(home)).unwrap_err();
            assert!(
                why.to_string().contains("a folder of its own"),
                "{wide}: {why}"
            );
        }
        for held in [
            "/home/ada/bin/plugin",
            "/opt/homebrew/Cellar/kubernetes-cli/1.36.0/bin/kubectl",
            "/usr/local/bin/aws",
        ] {
            assert_eq!(
                package_holdable(Path::new(held), Some(home)),
                Ok(()),
                "{held}"
            );
        }
    }

    #[test]
    fn a_plugin_reached_through_links_is_held_at_every_link_on_the_way() {
        let (_config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let place = tempfile::tempdir().unwrap();
        let (real, middle, first) = (
            place.path().join("keg/bin/plugin"),
            place.path().join("opt/plugin"),
            place.path().join("bin/plugin"),
        );
        for folder in ["keg/bin", "opt", "bin"] {
            std::fs::create_dir_all(place.path().join(folder)).unwrap();
        }
        std::fs::write(&real, "#!/bin/sh\n").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::os::unix::fs::symlink(&real, &middle).unwrap();
        std::os::unix::fs::symlink("../opt/plugin", &first).unwrap();
        let context = serde_json::json!({"users": [
            {"name": "ada", "user": {"exec": {"command": first.display().to_string()}}}
        ]})
        .to_string();
        let held =
            programs_run(&cluster.kubectl(), &context, Some(Path::new("/home/ada"))).unwrap();
        for link in [&first, &place.path().join("bin/../opt/plugin"), &real] {
            assert!(held.contains(link), "{} in {held:?}", link.display());
        }
        assert!(held.contains(&real.canonicalize().unwrap()), "{held:?}");
    }

    #[test]
    fn a_cluster_pools_name_is_never_a_docker_pools_and_never_reaches_one() {
        let (config, cluster) = (tempfile::tempdir().unwrap(), FakeCluster::new());
        let claim = claim_name(OURS, "team");
        cluster.vouch("ada", &claim, &claim, cluster.runner.key);
        add_cluster(
            config.path(),
            &cluster.kubectl(),
            &team(&cluster),
            Some(&cluster.pin().key.spelled()),
            &desktop(),
            Duration::ZERO,
        )
        .unwrap();
        let docker = FakeDocker::new(&inspected_ours());
        let refused = add(
            config.path(),
            &docker.docker(),
            &pool("team", Set::default()),
            &desktop(),
        )
        .unwrap_err();
        assert!(refused.to_string().contains("already"), "{refused}");
        // A Docker pool's own lookup never answers with a cluster pool's runner.
        assert!(runners::runner_for(config.path(), "team").is_err());
    }
}

/// The id Docker gives the container a runner is made again in (#4149), and its name.
const AGAIN: &str = "a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1a9a1";
const AGAIN_NAMED: &str = "first-0a0b0c0d";

/// A pool `first` added, whose container the person then removed outside purlis: Docker lists
/// no container of its id, and its home volume where `home_made` says when it was made. What
/// Docker makes next answers as runner [`AGAIN_NAMED`].
fn removed_outside_purlis(
    config: &Path,
    fake: &FakeDocker,
    ours: &Pinned,
    home_made: Option<&str>,
) -> Kept {
    let old = a_pool_added(config, fake, ours);
    fake.set("containers", "");
    fake.set(
        "volumes",
        if home_made.is_some() {
            "purlis-runner-first-19f34e7e-home\n"
        } else {
            ""
        },
    );
    fake.set("id", &format!("{AGAIN}\n"));
    makes(fake, AGAIN_NAMED, IMAGE_OF_FIRST, &successor_answers());
    let mut inspect: serde_json::Value = serde_json::from_str(&fake.file("inspect")).unwrap();
    inspect[0]["Id"] = AGAIN.into();
    fake.set("inspect", &inspect.to_string());
    let mut volume: serde_json::Value = serde_json::from_str(&fake.file("volume")).unwrap();
    volume[0]["CreatedAt"] = home_made.unwrap_or("2026-01-01T00:00:00Z").into();
    fake.set("volume", &volume.to_string());
    // Its home holds no conversation, unless a test says otherwise (#4859).
    fake.set("conversations", "conversations 0 0 0\n");
    std::fs::write(fake.file_path("log"), "").unwrap();
    old
}

fn make_again_here(config: &Path, fake: &FakeDocker, ours: &Pinned) -> Result<MadeAgain, Refused> {
    make_again_as(config, &fake.docker(), "first", AGAIN_NAMED, ours)
}

/// **A runner made before the mark is made again with nothing carried** (ruled 2026-11-08), as a
/// drain carries nothing from it: its row keeps no engine or home, or its image's purlis is older.
#[test]
fn a_runner_made_before_the_mark_is_made_again_with_nothing_carried() {
    for older in [false, true] {
        let config = tempfile::tempdir().unwrap();
        let ours = desktop();
        let fake = a_docker(&runner_answers());
        if older {
            removed_with_its_making_kept(config.path(), &fake, &ours);
            fake.set("version", "purlis 0.4.1 (release profile)\n");
        } else {
            removed_outside_purlis(config.path(), &fake, &ours, Some("2026-01-01T00:00:00Z"));
        }

        let again = make_again_here(config.path(), &fake, &ours).unwrap();

        assert!(!again.sign_ins_kept, "older image: {older}");
        // The carry writes the new home; the read of the old one for conversations does not.
        assert!(
            !fake.file("log").contains("target=/to"),
            "{}",
            fake.file("log")
        );
    }
}

/// **Make the runner again** (#4149): a runner removed outside purlis is made again beside it,
/// from the pool's own image and limits, on a home of its own with the sign-ins of the old home
/// carried over where that home is the one purlis made for it, paired, and kept as the pool's
/// runner; the gone one is removed, its home with it.
#[test]
fn a_runner_removed_outside_purlis_is_made_again_with_its_sign_ins_and_paired() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = removed_with_its_making_kept(config.path(), &fake, &ours);

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert!(again.sign_ins_kept);
    assert_eq!(again.kept.name(), AGAIN_NAMED);
    assert_eq!(again.kept.of.as_deref(), Some("first"));
    assert_eq!(again.kept.made.container.as_str(), AGAIN);
    assert_eq!(again.kept.pinned.device, successor_answers().device);
    // Only the runner made again is kept: the gone one is removed, and never drains.
    assert_eq!(
        runners::read(config.path()).unwrap(),
        vec![again.kept.clone()]
    );
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        AGAIN_NAMED
    );
    let log = fake.file("log");
    assert!(log.contains("--cpus 2 --memory 4096m"), "{log}");
    assert!(
        log.contains("type=volume,source=purlis-runner-first-19f34e7e-home,target=/from,readonly"),
        "the sign-ins were carried from the old home: {log}"
    );
    assert!(
        log.contains("volume rm --force purlis-runner-first-19f34e7e-home"),
        "{log}"
    );
    assert_ne!(old.made, again.kept.made);
}

/// A runner a chat ran on without the sandbox is made again with nothing carried, its home there
/// or not: a new runner starts on no sign-in that chat could have changed.
#[test]
fn a_runner_a_chat_ran_on_without_the_sandbox_is_made_again_with_nothing_carried() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_outside_purlis(config.path(), &fake, &ours, Some("2026-01-01T00:00:00Z"));
    crate::runnertaint::mark_pool(
        config.path(),
        "first",
        &crate::runnertaint::Marked::now(crate::runnertaint::Cause::Ran, None),
    )
    .unwrap();
    std::fs::write(fake.file_path("log"), "").unwrap();

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert!(!again.sign_ins_kept);
    let log = fake.file("log");
    assert!(!log.contains("target=/to"), "{log}");
}

/// Its home gone too, the runner is made again with nothing carried: its profiles are signed in
/// again.
#[test]
fn a_runner_whose_home_went_with_it_is_made_again_to_sign_in_again() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_outside_purlis(config.path(), &fake, &ours, None);

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert!(!again.sign_ins_kept);
    assert!(
        !fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
}

/// **A runner made again keeps the gone one held where its home holds a chat's conversation**
/// (#4859, the rule of #4633): its home is read by a container of the runner made again, and it
/// stays, draining and held, for the person to bring them back or discard them in Devices.
#[test]
fn a_runner_made_again_keeps_the_gone_ones_home_where_it_holds_a_conversation() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_with_its_making_kept(config.path(), &fake, &ours);
    fake.set("conversations", "conversations 3 3 0\n");

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert_eq!(again.old_home, OldHome::Held);
    let gone = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(gone.draining && gone.held, "{gone:?}");
    // Its sign-ins came already, so a later Discard or bring back carries none again.
    assert!(gone.carried, "{gone:?}");
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        again.kept.name()
    );
    let log = fake.file("log");
    assert!(!log.contains("volume rm"), "{log}");
    // Read alone: the home mounted read-only, and no home mounted to write to.
    let read = log
        .split("run --rm")
        .find(|run| run.contains(" seen /from - "))
        .expect(&log);
    assert!(
        read.contains("source=purlis-runner-first-19f34e7e-home,target=/from,readonly"),
        "{read}"
    );
    assert!(!read.contains("target=/to"), "{read}");
}

/// **A gone runner's home that holds no conversation goes as it did**: removed once the runner
/// is made again.
#[test]
fn a_runner_made_again_removes_the_gone_ones_home_where_it_holds_none() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_outside_purlis(config.path(), &fake, &ours, Some("2026-01-01T00:00:00Z"));
    fake.set("conversations", "conversations 0 0 0\n");

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert_eq!(again.old_home, OldHome::Removed);
    assert_eq!(runners::read(config.path()).unwrap(), vec![again.kept]);
    let log = fake.file("log");
    assert!(
        log.contains("volume rm --force purlis-runner-first-19f34e7e-home"),
        "{log}"
    );
}

/// **A gone runner's home that could not be read is kept, held** (#4859): Make the runner again
/// is pressed once, and no later look is sure to read it, so the person decides in Devices.
#[test]
fn a_runner_made_again_holds_the_gone_one_whose_home_could_not_be_read() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_outside_purlis(config.path(), &fake, &ours, Some("2026-01-01T00:00:00Z"));
    fake.set("conversations", "");

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert_eq!(again.old_home, OldHome::Unread);
    let gone = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(gone.draining && gone.held, "{gone:?}");
    assert!(
        !fake.file("log").contains("volume rm"),
        "{}",
        fake.file("log")
    );
}

/// What a home printed as it was made in the tests below (#4167).
const HOME_CREATED: &str = "2099-06-01T10:00:00+02:00";

/// Docker's home volume, as it is, printing `at` as when it was made.
fn home_prints(fake: &FakeDocker, at: &str) {
    let mut volume: serde_json::Value = serde_json::from_str(&fake.file("volume")).unwrap();
    volume[0]["CreatedAt"] = at.into();
    fake.set("volume", &volume.to_string());
}

/// A pool added on engine `engine-a` whose home printed [`HOME_CREATED`] as it was made (#4166,
/// #4167), then its container removed outside purlis with its home left.
fn removed_with_its_making_kept(config: &Path, fake: &FakeDocker, ours: &Pinned) -> Kept {
    fake.set("engine", "engine-a\n");
    home_prints(fake, HOME_CREATED);
    removed_outside_purlis(config, fake, ours, Some(HOME_CREATED))
}

/// **A runner keeps the engine that made it and its home's `CreatedAt`** (#4166, #4167), and
/// they stay when it is read back.
#[test]
fn a_runner_keeps_its_engine_and_its_homes_making_through_the_file() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);

    let kept = a_pool_added(config.path(), &fake, &desktop());

    assert_eq!(kept.engine.as_deref(), Some("engine-a"));
    assert_eq!(kept.home_created.as_deref(), Some(HOME_CREATED));
    let read = runners::runner_for(config.path(), "first").unwrap();
    assert_eq!(read, kept);
}

/// **Sign-ins come from the runner's own home whatever the clocks say** (#4167): this home's
/// time is far past its pairing, which the clock rule would refuse, and it prints what was kept.
#[test]
fn a_home_still_printing_what_was_kept_gives_its_sign_ins_whatever_the_clocks_say() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_with_its_making_kept(config.path(), &fake, &ours);

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert!(again.sign_ins_kept, "{}", fake.file("log"));
}

/// **A volume made again under the same name gives nothing** (#4167), even with a time the clock
/// rule would pass.
#[test]
fn a_volume_made_again_under_the_runners_name_gives_nothing() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_with_its_making_kept(config.path(), &fake, &ours);
    home_prints(&fake, "2026-01-01T00:00:00Z");

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert!(!again.sign_ins_kept);
    assert!(
        !fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
}

/// **Make the runner again makes nothing on another engine** (#4166).
#[test]
fn a_runner_is_not_made_again_on_another_engine() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = removed_with_its_making_kept(config.path(), &fake, &ours);
    fake.set("engine", "engine-b\n");

    let refused = make_again_here(config.path(), &fake, &ours).unwrap_err();

    assert!(refused.to_string().contains("another engine"), "{refused}");
    assert!(!fake.file("log").contains("run "), "{}", fake.file("log"));
    assert_eq!(runners::runner_for(config.path(), "first").unwrap(), old);
}

/// **An update makes no runner on another engine** (#4166): the pool stays on the one it runs on.
#[test]
fn a_follow_makes_nothing_on_another_engine() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    let old = a_pool_added(config.path(), &fake, &ours);
    fake.set("engine", "engine-b\n");
    std::fs::write(fake.file_path("log"), "").unwrap();
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();

    let refused = follow(config.path(), &fake.docker(), "first", &new_image, &ours);

    assert!(refused.is_err());
    assert!(!fake.file("log").contains("run "), "{}", fake.file("log"));
    assert_eq!(runners::runner_for(config.path(), "first").unwrap(), old);
}

/// **Removing a pool whose runner is on another engine touches nothing there** (#4325), and names
/// what stays and how to remove it. The pool is forgotten, so one whose engine is gone for good
/// can still be removed.
#[test]
fn a_pool_removed_while_another_engine_answers_names_what_stays_there() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    let kept = a_pool_added(config.path(), &fake, &ours);
    fake.set("engine", "engine-b\n");
    std::fs::write(fake.file_path("log"), "").unwrap();

    assert!(on_another_engine(config.path(), &fake.docker(), "first"));
    let removed = remove(config.path(), &fake.docker(), "first", None)
        .unwrap()
        .unwrap();

    assert!(!fake.file("log").contains(" rm"), "{}", fake.file("log"));
    assert!(removed.forgotten);
    let left = removed.left().unwrap();
    assert!(
        left.contains(&format!(
            "docker container rm --force {}",
            kept.made.container.as_str()
        )),
        "{left}"
    );
    assert!(
        left.contains(&format!(
            "docker volume rm --force {}",
            kept.made.runner.volume()
        )),
        "{left}"
    );
    assert!(left.contains("stays"), "{left}");
    assert!(left.contains("engine-a"), "names the engine: {left}");
    assert!(left.contains("chats"), "{left}");
    assert!(left.contains("sign-ins"), "{left}");
    assert!(runners::runner_for(config.path(), "first").is_err());
    assert!(
        !runners::pools(config.path())
            .unwrap()
            .iter()
            .any(|pool| pool.name() == "first")
    );
}

/// **A pool's draining runner on another engine is named too**, beside the pool's own (#4325).
#[test]
fn a_pool_removed_on_another_engine_names_each_of_its_runners() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    a_pool_draining(config.path(), &fake);
    let names: Vec<String> = runners::read(config.path())
        .unwrap()
        .iter()
        .map(|kept| kept.made.runner.volume())
        .collect();
    assert_eq!(names.len(), 2);
    fake.set("engine", "engine-b\n");

    let left = remove(config.path(), &fake.docker(), "first", None)
        .unwrap()
        .unwrap()
        .left()
        .unwrap();

    for volume in names {
        assert!(left.contains(&volume), "{left}");
    }
}

/// **Where nothing says which engine answers, a removal touches nothing and keeps the row**
/// (#4325): what is by name might be another engine's.
#[test]
fn a_runner_is_not_removed_where_no_engine_says_which_it_is() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    a_pool_added(config.path(), &fake, &ours);
    assert!(!on_another_engine(config.path(), &fake.docker(), "first"));
    fake.set("engine", "\n");
    assert!(!on_another_engine(config.path(), &fake.docker(), "first"));
    std::fs::write(fake.file_path("log"), "").unwrap();

    let removed = remove(config.path(), &fake.docker(), "first", None)
        .unwrap()
        .unwrap();

    assert!(!fake.file("log").contains(" rm"), "{}", fake.file("log"));
    assert!(!removed.forgotten);
    assert!(removed.left().unwrap().contains("can be removed again"));
    assert!(runners::runner_for(config.path(), "first").is_ok());
}

/// **A draining runner is not drained on another engine's word** (#4166): its row stays.
#[test]
fn a_draining_runner_stays_while_another_engine_answers() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    a_pool_draining(config.path(), &fake);
    let name = "first";
    let kept = runners::named(config.path(), name).unwrap().unwrap();
    assert!(kept.draining);
    assert_eq!(kept.engine.as_deref(), Some("engine-a"));
    fake.set("engine", "engine-b\n");
    std::fs::write(fake.file_path("log"), "").unwrap();

    assert!(drain(config.path(), &fake.docker(), name, None).is_err());

    assert!(!fake.file("log").contains(" rm"), "{}", fake.file("log"));
    assert_eq!(runners::named(config.path(), name).unwrap(), Some(kept));
}

/// **A draining runner the engine that made it no longer lists is removed** (#4168), with what
/// its own home holds carried; another engine's word removes nothing.
#[test]
fn a_draining_runner_removed_outside_purlis_goes_with_its_own_homes_sign_ins_carried() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);
    a_pool_draining(config.path(), &fake);
    // The fake has one volume, and making the successor printed over it.
    home_prints(&fake, HOME_CREATED);
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    fake.set("containers", "");

    fake.set("engine", "engine-b\n");
    assert!(drain_removed(config.path(), &fake.docker(), "first").is_err());
    assert!(runners::named(config.path(), "first").unwrap().is_some());

    fake.set("engine", "engine-a\n");
    drain_removed(config.path(), &fake.docker(), "first").unwrap();
    assert!(
        fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
    assert_eq!(runners::named(config.path(), "first").unwrap(), None);
}

/// A home that is not its own gives nothing as a removed draining runner goes (#4168).
#[test]
fn a_draining_runner_removed_outside_purlis_takes_nothing_from_a_home_made_since() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);
    a_pool_draining(config.path(), &fake);
    // The fake has one volume, and making the successor printed over it.
    home_prints(&fake, HOME_CREATED);
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    fake.set("containers", "");
    home_prints(&fake, "2026-01-01T00:00:00Z");

    drain_removed(config.path(), &fake.docker(), "first").unwrap();

    assert!(
        !fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
    assert_eq!(runners::named(config.path(), "first").unwrap(), None);
}

/// A removal that failed does not carry again at the next look (#4168).
#[test]
fn a_draining_runner_removed_outside_purlis_carries_once() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);
    a_pool_draining(config.path(), &fake);
    // The fake has one volume, and making the successor printed over it.
    home_prints(&fake, HOME_CREATED);
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    fake.set("containers", "");
    fake.set("rm-fails-volume", "1");

    drain_removed(config.path(), &fake.docker(), "first").unwrap();
    assert!(
        fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
    assert!(
        runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .carried
    );
    std::fs::write(fake.file_path("log"), "").unwrap();
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    drain_removed(config.path(), &fake.docker(), "first").unwrap();

    assert!(
        !fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
}

/// With no engine kept, a runner is not taken as removed (#4168).
#[test]
fn a_draining_runner_with_no_engine_kept_is_not_taken_as_removed() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    fake.set("containers", "");

    assert!(drain_removed(config.path(), &fake.docker(), "first").is_err());
    assert!(runners::named(config.path(), "first").unwrap().is_some());
}

/// A runner the engine still lists is not drained this way (#4168).
#[test]
fn a_draining_runner_still_listed_is_not_taken_as_removed() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    a_pool_draining(config.path(), &fake);
    fake.set("containers", &format!("{ID}\n"));

    assert!(drain_removed(config.path(), &fake.docker(), "first").is_err());
    assert!(runners::named(config.path(), "first").unwrap().is_some());
}

/// A home made after the runner was paired is not the one purlis made for it, so none of it is
/// carried: whoever made it could have put anything there.
#[test]
fn a_home_made_since_the_runner_was_paired_gives_it_nothing() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    removed_outside_purlis(config.path(), &fake, &ours, Some("2099-01-01T00:00:00Z"));

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert!(!again.sign_ins_kept);
    assert!(
        !fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
}

/// A runner Docker still lists, only stopped or suspended, is never made again: it resumes.
#[test]
fn a_runner_docker_still_lists_is_not_made_again() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = a_pool_added(config.path(), &fake, &ours);
    fake.set("containers", &format!("{ID}\n"));
    std::fs::write(fake.file_path("log"), "").unwrap();

    let refused = make_again_here(config.path(), &fake, &ours).unwrap_err();

    assert!(refused.to_string().contains("still there"), "{refused}");
    assert!(!fake.file("log").contains("run "), "{}", fake.file("log"));
    assert_eq!(runners::read(config.path()).unwrap(), vec![old]);
}

/// A runner made again that does not pair is taken back whole, and the pool stays as it was.
#[test]
fn a_runner_made_again_that_does_not_pair_is_taken_back_and_the_pool_stays() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = removed_outside_purlis(config.path(), &fake, &ours, Some("2026-01-01T00:00:00Z"));
    fake.set("paired", "not a pin\n");

    assert!(make_again_here(config.path(), &fake, &ours).is_err());

    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rm --force --volumes {AGAIN}")),
        "{log}"
    );
    assert!(
        log.contains(&format!(
            "volume rm --force purlis-runner-{AGAIN_NAMED}-19f34e7e-home"
        )),
        "{log}"
    );
    assert!(
        !log.contains("volume rm --force purlis-runner-first-19f34e7e-home\n"),
        "{log}"
    );
    assert_eq!(runners::read(config.path()).unwrap(), vec![old]);
}

/// The name a runner made again is drawn: the pool's, and eight hex digits.
#[test]
fn a_runner_made_again_is_named_for_its_pool() {
    let named = crate::dockerpool::remade_name("first").unwrap();
    assert!(named.starts_with("first-"), "{named}");
    assert_eq!(named.len(), "first-".len() + 8, "{named}");
    let image = crate::dockerpool::Image::pinned(IMAGE_OF_FIRST).unwrap();
    let user = crate::dockerpool::User::new(10001, 10001).unwrap();
    assert!(Runner::new(&named, image, user, "/home/purlis").is_ok());
}

/// **A kept runner reads back as it was made** (#4286): every link checks its container against
/// these, so a pool of its own limits must not read as the defaults.
#[test]
fn a_runner_of_a_pool_with_its_own_limits_reads_back_with_them() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let mut inspect = inspected_ours();
    inspect[0]["HostConfig"]["NanoCpus"] = 1_500_000_000_u64.into();
    fake.set("inspect", &inspect.to_string());
    let set = Set {
        millicpus: Some(1500),
        ..Set::default()
    };
    add(config.path(), &fake.docker(), &pool("first", set), &ours).unwrap();
    let kept = runners::runner_for(config.path(), "first").unwrap();
    assert_eq!(kept.made.runner.limits().millicpus(), 1500);
    assert!(
        runners::changes_waiting(config.path(), "first")
            .unwrap()
            .is_empty()
    );
}

/// **A changed limit waits, and nothing moves until the runner is replaced** (#4286): the running
/// runner stays checked as it was made, Replace leaves it draining with its chats, and new chats
/// start on the new one.
#[test]
fn replacing_a_runner_holds_the_new_one_to_the_change_and_drains_the_old() {
    use crate::poollimits::LimitId;
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = a_pool_added(config.path(), &fake, &ours);
    let next = "first-0a1b2c3d";

    // Nothing waits: Replace makes nothing.
    assert!(
        replace_as(config.path(), &fake.docker(), "first", next, &ours)
            .unwrap()
            .is_none()
    );

    runners::set_pool_limit(config.path(), "first", LimitId::Cpus, Some(1500)).unwrap();
    assert_eq!(
        runners::changes_waiting(config.path(), "first").unwrap(),
        vec![LimitId::Cpus]
    );
    // The change alone leaves the running runner as it was made, so its links still pass.
    let running = runners::runner_for(config.path(), "first").unwrap();
    assert_eq!(running.made, old.made);
    assert_eq!(running.made.runner.limits().millicpus(), 2000);
    assert!(runners::draining(config.path()).unwrap().is_empty());

    let answers = successor_answers();
    makes(&fake, next, IMAGE_OF_FIRST, &answers);
    let mut inspect: serde_json::Value = serde_json::from_str(&fake.file("inspect")).unwrap();
    inspect[0]["HostConfig"]["NanoCpus"] = 1_500_000_000_u64.into();
    fake.set("inspect", &inspect.to_string());
    let kept = replace_as(config.path(), &fake.docker(), "first", next, &ours)
        .unwrap()
        .expect("a runner made beside the old one");

    assert_eq!(kept.name(), next);
    assert_eq!(kept.of.as_deref(), Some("first"));
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        next
    );
    let draining = runners::draining(config.path()).unwrap();
    assert_eq!(draining.len(), 1);
    assert_eq!(draining[0].made.runner.name(), old.made.runner.name());
    // The old one still reads as it was made, so a link to its running chats still passes.
    assert_eq!(draining[0].made.runner.limits().millicpus(), 2000);
    assert!(
        runners::changes_waiting(config.path(), "first")
            .unwrap()
            .is_empty()
    );
    assert!(
        fake.file("log").contains("--cpus 1.500"),
        "{}",
        fake.file("log")
    );
}

/// **A limit's checks hold across limits** (#4286): `/tmp` no larger than the memory it counts on.
#[test]
fn a_shape_change_is_refused_as_a_new_pool_would_be_and_a_reset_is_a_change_back() {
    use crate::poollimits::LimitId;
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let refused =
        runners::set_pool_limit(config.path(), "first", LimitId::Tmp, Some(8192)).unwrap_err();
    assert!(
        refused.to_string().contains("no larger than its memory"),
        "{refused}"
    );
    assert!(
        runners::changes_waiting(config.path(), "first")
            .unwrap()
            .is_empty()
    );
    // A reset is a change back: nothing waits.
    runners::set_pool_limit(config.path(), "first", LimitId::Memory, Some(8192)).unwrap();
    assert_eq!(
        runners::changes_waiting(config.path(), "first").unwrap(),
        vec![LimitId::Memory]
    );
    runners::set_pool_limit(config.path(), "first", LimitId::Memory, None).unwrap();
    assert!(
        runners::changes_waiting(config.path(), "first")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_project_pool_this_machine_does_not_keep_starts_nothing_and_never_runs_here() {
    let config = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let plane = plane.path();
    for workspace in ["ide", "web", "here"] {
        let folder = plane.join("workspaces").join(workspace);
        std::fs::create_dir_all(&folder).unwrap();
    }
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store
            .set_project_chats_run_on(plane, Some("first"))
            .unwrap();
        store
            .set_chats_run_on(plane, "web", Some("second"))
            .unwrap();
        store.set_chats_run_here(plane, "here").unwrap();
    })
    .unwrap();
    let refused = runs_on(config.path(), plane, Some("ide")).unwrap_err();
    assert!(
        refused.starts_with("This project runs its chats on pool first"),
        "{refused}"
    );
    assert_eq!(runs_on(config.path(), plane, Some("here")), Ok(None));
    // A chat at the project's root moves no clone, so it stays here.
    assert_eq!(runs_on(config.path(), plane, None), Ok(None));
    // A put-back closes what nothing took back on the project's pool, as `ide` follows it.
    assert_eq!(
        workspaces_on_pools(config.path(), plane),
        [
            ("first".to_owned(), vec!["ide".to_owned()]),
            ("second".to_owned(), vec!["web".to_owned()]),
        ]
        .into()
    );
    // Fetch-back asks about `ide` there only once it has run a chat there.
    assert_eq!(
        workspaces_to_fetch(config.path(), plane),
        [("second".to_owned(), vec!["web".to_owned()])].into()
    );
    let chosen = crate::machine::StartChoice::Pool("gone".to_owned());
    let refused = chat_place(config.path(), plane, Some("here"), Some(&chosen)).unwrap_err();
    assert!(
        refused.starts_with("This chat was to start on pool gone"),
        "{refused}"
    );
}

#[test]
fn a_start_on_a_pool_at_the_projects_root_is_refused_and_never_runs_here() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    let chosen = crate::machine::StartChoice::Pool("team".to_owned());
    let refused = chat_place(config.path(), plane, None, Some(&chosen)).unwrap_err();
    assert!(refused.contains("Start it in a workspace"), "{refused}");
}

/// A pool `first` draining its runner `first`, which had stopped before its drain began, and
/// whose home Docker says holds `found` conversations. The log is emptied.
fn a_stopped_runner_draining(config: &std::path::Path, fake: &FakeDocker, found: u32) {
    a_pool_draining(config, fake);
    let mut stopped = inspected_ours();
    stopped[0]["State"]["Running"] = false.into();
    stopped[0]["State"]["FinishedAt"] = "2026-11-01T00:00:00Z".into();
    fake.set("inspect", &stopped.to_string());
    fake.set(
        "conversations",
        &format!("conversations {found} {found} 0\n"),
    );
    fake.set("containers", &format!("{ID}\n"));
    std::fs::write(fake.file_path("log"), "").unwrap();
}

/// **A stopped draining runner whose home holds no conversation is noted before a look wakes it**
/// (#10093, ruled 2026-12-21): its stop counts as one from before its drain, so once it runs a look
/// asks it, and a stop after that holds it again. Seen red: a stop during its drain held it for
/// good, woken or not.
#[test]
fn a_stopped_runner_noted_before_its_wake_is_asked_once_it_runs() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 0);
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    let stopped = fake.docker().ran(&kept.made).unwrap();
    assert_eq!(
        drain_look(&kept, stopped),
        DrainLook::Held,
        "it stopped during its drain"
    );

    note_before_its_wake(config.path(), &fake.docker(), "first").unwrap();

    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(!kept.held);
    let woken = crate::dockerpool::Ran {
        running: true,
        ..stopped
    };
    assert_eq!(drain_look(&kept, woken), DrainLook::Ask);
    let stopped_again = ran(false, stopped.finished.map(|at| at + 1));
    assert_eq!(drain_look(&kept, stopped_again), DrainLook::Held);
}

/// **Only a stopped runner not held is noted before a wake**: a held one is the person's, and one
/// that runs is asked as it is.
#[test]
fn only_a_stopped_runner_not_held_is_noted_before_its_wake() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let before = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(note_before_its_wake(config.path(), &fake.docker(), "first").is_err());
    assert_eq!(
        runners::named(config.path(), "first").unwrap().unwrap(),
        before
    );

    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 0);
    hold(config.path(), "first").unwrap();
    let before = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(note_before_its_wake(config.path(), &fake.docker(), "first").is_err());
    assert_eq!(
        runners::named(config.path(), "first").unwrap().unwrap(),
        before
    );
}

/// **A stopped runner whose home holds a chat's conversation is held** (#4633, ruled 2026-11-02):
/// read by a container of the pool's runner's image, its home mounted read-only, and the runner
/// itself never started.
#[test]
fn a_stopped_runner_whose_home_holds_a_conversation_is_held() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);

    assert!(held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap());

    assert!(
        runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
    let log = fake.file("log");
    let read = log
        .lines()
        .find(|line| line.starts_with("run --rm"))
        .expect(&log);
    assert!(read.contains("target=/from,readonly"), "{read}");
    assert!(read.contains(NEW), "{read}");
    assert!(!read.contains("target=/to"), "{read}");
    assert!(!log.contains("start "), "{log}");
}

/// **A stopped runner whose home holds no conversation is not held**, and goes as it did.
#[test]
fn a_stopped_runner_whose_home_holds_none_is_not_held() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 0);

    assert!(!held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap());

    assert!(
        !runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
}

/// **A home that could not be read says nothing of it**: refused, and the runner stays as it was,
/// neither held nor removed.
#[test]
fn a_home_that_could_not_be_read_leaves_its_runner_as_it_was() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 0);
    fake.set("conversations", "");

    assert!(held_for_its_conversations(config.path(), &fake.docker(), "first").is_err());

    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(kept.draining && !kept.held, "{kept:?}");
}

/// **Removing a pool discards a held runner's conversations only where the person was asked about
/// that runner** (#4860, D-4860-1): its question names each held runner, and a removal that names
/// none, or not this one, removes nothing. Named, the held runner goes with the pool.
#[test]
fn a_pool_with_a_held_runner_is_removed_only_once_the_person_was_asked_about_it() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);
    assert!(held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap());
    assert_eq!(
        held_of(config.path(), &fake.docker(), "first").unwrap(),
        ["first"]
    );

    let refused = remove(config.path(), &fake.docker(), "first", None).unwrap_err();
    assert!(refused.to_string().contains("runner first"), "{refused}");
    let refused = remove_discarding(
        config.path(),
        &fake.docker(),
        "first",
        None,
        &["another".to_owned()],
    )
    .unwrap_err();
    assert!(refused.to_string().contains("runner first"), "{refused}");
    assert_eq!(runners::read(config.path()).unwrap().len(), 2);
    assert!(
        !fake.file("log").contains("volume rm"),
        "{}",
        fake.file("log")
    );

    remove_discarding(
        config.path(),
        &fake.docker(),
        "first",
        None,
        &["first".to_owned()],
    )
    .unwrap();

    assert!(runners::read(config.path()).unwrap().is_empty());
    assert!(runners::pools(config.path()).unwrap().is_empty());
}

/// **A runner that stopped during its drain is held as the window shows it**, before any look
/// noted it, so removing its pool asks about it too.
#[test]
fn a_runner_a_look_would_hold_is_named_among_the_held_before_it_is_noted() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    let mut stopped = inspected_ours();
    stopped[0]["State"]["Running"] = false.into();
    stopped[0]["State"]["FinishedAt"] = "2026-11-01T00:00:00Z".into();
    fake.set("inspect", &stopped.to_string());
    runners::note_locked(
        config.path(),
        "first",
        |kept| kept.last_stop = Some(1),
        &runners::lock(config.path()),
    )
    .unwrap();

    assert_eq!(
        held_of(config.path(), &fake.docker(), "first").unwrap(),
        ["first"]
    );
}

/// **A draining runner whose container went with its home kept may hold a conversation**, so
/// removing its pool asks about it; one whose home went too holds none, and is not named (#4860).
#[test]
fn a_gone_runner_is_named_only_where_its_home_is_still_there() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    fake.set("inspect", "no such container");
    fake.set("containers", "");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");

    assert_eq!(
        held_of(config.path(), &fake.docker(), "first").unwrap(),
        ["first"]
    );

    fake.set("volumes", "");
    assert!(
        held_of(config.path(), &fake.docker(), "first")
            .unwrap()
            .is_empty()
    );
}

/// **A runner discarded while its home was read is not said to be held** (#4861): the home is
/// read outside the runners lock, so what changed meanwhile is looked at again under it, and a
/// runner that no longer stands as it did is left to the next look.
#[test]
fn a_runner_discarded_while_its_home_was_read_is_not_said_to_be_held() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);
    // Discard pressed during the read: the runner's row is gone once the read ends.
    let file = |root: &Path| crate::machine::dir(root).join(crate::machine::RUNNERS_FILE);
    let discarded = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(crate::machine::dir(discarded.path())).unwrap();
    std::fs::copy(file(config.path()), file(discarded.path())).unwrap();
    runners::forget(discarded.path(), "first").unwrap();
    fake.set(
        "during-run",
        &format!(
            "cat '{}' > '{}'\n",
            file(discarded.path()).display(),
            file(config.path()).display()
        ),
    );

    // Docker lists the home the read's mount made again of its name.
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");

    assert!(!held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap());

    assert!(runners::named(config.path(), "first").unwrap().is_none());
    // A home the read's mount made again of its name goes with it.
    let log = fake.file("log");
    assert!(
        log.contains("volume rm --force purlis-runner-first-19f34e7e-home"),
        "{log}"
    );
}

/// **A runner that changed while its home was read is read again**, not held on a read of how
/// it stood before.
#[test]
fn a_runner_that_changed_while_its_home_was_read_is_read_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);
    let file = |root: &Path| crate::machine::dir(root).join(crate::machine::RUNNERS_FILE);
    let changed = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(crate::machine::dir(changed.path())).unwrap();
    std::fs::copy(file(config.path()), file(changed.path())).unwrap();
    runners::note_locked(
        changed.path(),
        "first",
        |kept| kept.last_stop = Some(7),
        &runners::lock(changed.path()),
    )
    .unwrap();
    fake.set(
        "during-run",
        &format!(
            "cat '{}' > '{}'\n",
            file(changed.path()).display(),
            file(config.path()).display()
        ),
    );

    let refused = held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap_err();

    assert!(refused.to_string().contains("changed while"), "{refused}");
    assert!(
        !runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
}

/// **A read that finishes clears its pace**: the next failure waits ten minutes again, not twice
/// the last.
#[test]
fn a_read_that_finishes_clears_its_pace() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 0);
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    let whose = (
        config.path().to_path_buf(),
        kept.made.container.as_str().to_owned(),
    );
    let at = std::time::Instant::now();
    conversation_reads().failed(&whose, "it failed", at - read_again_after(1) * 2);
    assert!(conversation_reads().waiting(&whose, at).is_none());

    assert!(!held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap());

    conversation_reads().failed(&whose, "it failed", at);
    let waiting = conversation_reads().waiting(&whose, at).unwrap();
    assert!(waiting.contains("in about 10 minutes"), "{waiting}");
}

/// **A runner stopped before its drain that no look has read may hold a conversation**, so
/// removing its pool asks about it (#4860).
#[test]
fn a_runner_no_look_has_read_yet_is_named_among_those_that_may_hold_conversations() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);
    // Its stop was noted as its drain began: it stopped before it.
    let before = runners::named(config.path(), "first").unwrap().unwrap();
    let ran = fake.docker().ran(&before.made).unwrap();
    runners::note_locked(
        config.path(),
        "first",
        |kept| kept.last_stop = Some(ran.finished.unwrap_or(0)),
        &runners::lock(config.path()),
    )
    .unwrap();
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert_eq!(
        drain_look(&kept, fake.docker().ran(&kept.made).unwrap()),
        DrainLook::StoppedBefore
    );

    assert_eq!(
        held_of(config.path(), &fake.docker(), "first").unwrap(),
        ["first"]
    );
    assert!(remove(config.path(), &fake.docker(), "first", None).is_err());
}

/// **A home whose read failed is not read again at once** (#4861): each failure waits longer
/// before the next, so a Docker that cannot read it is not asked at every look.
#[test]
fn a_home_whose_read_failed_is_not_read_again_at_the_next_look() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);
    fake.set("conversations", "");
    held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap_err();
    fake.set("conversations", "conversations 2 2 0\n");
    std::fs::write(fake.file_path("log"), "").unwrap();

    let refused = held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap_err();

    assert!(refused.to_string().contains("read again"), "{refused}");
    let log = fake.file("log");
    assert!(!log.contains("run --rm"), "{log}");
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert!(kept.draining && !kept.held, "{kept:?}");
}

/// **A read that keeps failing waits twice as long each time**, from ten minutes to four hours.
#[test]
fn a_read_that_keeps_failing_waits_twice_as_long_each_time_up_to_four_hours() {
    use std::time::Duration;
    let minutes = |n: u64| Duration::from_secs(n * 60);
    assert_eq!(read_again_after(1), minutes(10));
    assert_eq!(read_again_after(2), minutes(20));
    assert_eq!(read_again_after(5), minutes(160));
    assert_eq!(read_again_after(6), minutes(240));
    assert_eq!(read_again_after(u32::MAX), minutes(240));
}

/// **A home made of its name since its container went holds nothing of it** (#4167), so it is
/// not read for its conversations.
#[test]
fn a_home_made_since_its_container_went_is_not_read_for_conversations() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    fake.set("engine", "engine-a\n");
    home_prints(&fake, HOME_CREATED);
    a_stopped_runner_draining(config.path(), &fake, 2);
    fake.set("inspect", "no such container");
    fake.set("containers", "");
    fake.set("volumes", "purlis-runner-first-19f34e7e-home\n");
    home_prints(&fake, "2026-01-01T00:00:00Z");

    assert!(!held_for_its_conversations(config.path(), &fake.docker(), "first").unwrap());

    assert!(
        !fake.file("log").contains("target=/from"),
        "{}",
        fake.file("log")
    );
}

/// How a look carries: it holds what it can't, and waits after a try. No chat runs, and the pool's
/// runner keeps no profile more.
const AS_A_LOOK: Carrying<'static> = Carrying {
    hold: true,
    paced: true,
    runs_none: &|| Ok(()),
    keeps: &|_| false,
};

/// [`a_stopped_runner_draining`], made since the mark: a look carries from no other.
fn a_stopped_runner_since_the_mark(config: &std::path::Path, fake: &FakeDocker, found: u32) {
    fake.set("engine", "engine-a\n");
    home_prints(fake, HOME_CREATED);
    a_stopped_runner_draining(config, fake, found);
}

fn first_kept(config: &std::path::Path) -> Kept {
    runners::named(config, "first").unwrap().unwrap()
}

/// **A look carries a stopped runner's conversations itself** (#10753, D-DISK-10): copied to the
/// pool's runner by a container named for the old home, none left, so the runner is not held, and
/// its stop counts as one from before its drain. Nothing is started or removed by the carry.
#[test]
fn a_runner_whose_conversations_are_all_carried_is_not_held() {
    for held_before in [false, true] {
        let config = tempfile::tempdir().unwrap();
        let fake = a_docker(&runner_answers());
        a_stopped_runner_since_the_mark(config.path(), &fake, 0);
        fake.set("conversations", "conversations 2 0 0\n");
        if held_before {
            hold(config.path(), "first").unwrap();
        }

        let carry =
            carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap();

        assert_eq!(carry, Carry::All { found: 2 });
        let kept = first_kept(config.path());
        assert!(kept.draining && !kept.held, "{kept:?}");
        assert_eq!(
            drain_look(&kept, fake.docker().ran(&kept.made).unwrap()),
            DrainLook::StoppedBefore
        );
        let log = fake.file("log");
        assert!(
            log.contains("--name purlis-runner-first-19f34e7e-carry "),
            "{log}"
        );
        for never in ["container rm", "volume rm", "container stop", "start "] {
            assert!(!log.contains(never), "{never} in {log}");
        }

        std::fs::write(fake.file_path("log"), "").unwrap();
        let again =
            carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap();
        assert_eq!(again, Carry::All { found: 0 });
        assert!(
            !fake.file("log").contains("run --rm"),
            "a home that stands still is not read again"
        );
    }
}

/// **What is left holds the runner, named with why** (#10753), and the next look waits before it
/// tries again, while a person's press does not.
#[test]
fn a_conversation_that_could_not_be_carried_holds_its_runner_and_is_named() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_since_the_mark(config.path(), &fake, 0);
    fake.set(
        "conversations",
        "left opencode - ses_1\nconversations 2 1 1\n",
    );

    let carry = carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap();

    let left = Carry::Kept(NotCarried {
        rule: None,
        left: vec![crate::dockerpool::LeftConversation {
            id: Some("ses_1".to_owned()),
            profile: None,
            why: crate::dockerpool::NotCopied::Opencode,
        }],
    });
    assert_eq!(carry, left);
    assert!(first_kept(config.path()).held);
    let next = carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap();
    assert!(matches!(next, Carry::Waits(_)), "{next:?}");
    let pressed = Carrying {
        paced: false,
        ..AS_A_LOOK
    };
    assert_eq!(
        carry_conversations(config.path(), &fake.docker(), "first", &pressed).unwrap(),
        left
    );
}

/// **Nothing is copied across a runner a chat ran on without the sandbox** (#10753), as Bring back
/// copies nothing: the runner is held, and says that rule and whose conversations they are.
#[test]
fn a_runner_that_ran_without_the_sandbox_is_held_with_nothing_copied() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_since_the_mark(config.path(), &fake, 0);
    fake.set(
        "conversations",
        "left read work 0b5e\nconversations 1 1 0\n",
    );
    crate::runnertaint::mark(config.path(), &first_kept(config.path()).made.container).unwrap();

    let carry = carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap();

    let Carry::Kept(kept) = carry else {
        panic!("{carry:?}")
    };
    assert_eq!(kept.rule, Some(NoCarry::WithoutTheSandbox));
    assert_eq!(kept.left[0].id.as_deref(), Some("0b5e"));
    assert!(first_kept(config.path()).held);
    let log = fake.file("log");
    assert!(!log.contains("target=/to"), "{log}");
}

/// **A copy cut short changes nothing here, and the next look finishes it** (#10753): the runner
/// stays whole, neither held nor removed.
#[test]
fn a_carry_cut_short_leaves_the_runner_and_the_next_look_finishes_it() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_since_the_mark(config.path(), &fake, 2);
    // The read finishes, and the copy after it says nothing.
    fake.set(
        "during-run",
        &format!(
            "grep -q -e '-carry ' '{}' && : > '{}'\n",
            fake.file_path("log").display(),
            fake.file_path("conversations").display()
        ),
    );
    let before = first_kept(config.path());

    carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap_err();

    assert_eq!(first_kept(config.path()), before);
    let log = fake.file("log");
    for never in ["container rm", "volume rm"] {
        assert!(!log.contains(never), "{never} in {log}");
    }

    std::fs::remove_file(fake.file_path("during-run")).unwrap();
    fake.set("conversations", "conversations 2 0 0\n");
    assert_eq!(
        carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap(),
        Carry::All { found: 2 }
    );
}

/// **A profile the pool's runner does not keep yet is kept there first** (#10753): after an update
/// it keeps none until a chat starts, so without this no conversation of one could ever come.
#[test]
fn a_profile_the_new_runner_does_not_keep_yet_is_kept_there_and_the_copy_tried_again() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_since_the_mark(config.path(), &fake, 0);
    fake.set(
        "conversations",
        "left profile work 0b5e\nleft profile work 1c6f\nconversations 2 2 0\n",
    );
    let asked = std::cell::RefCell::new(Vec::new());
    let keeps = |profiles: &[String]| {
        asked.borrow_mut().push(profiles.to_vec());
        fake.set("conversations", "conversations 2 0 0\n");
        true
    };

    let carry = carry_conversations(
        config.path(),
        &fake.docker(),
        "first",
        &Carrying {
            keeps: &keeps,
            ..AS_A_LOOK
        },
    )
    .unwrap();

    assert_eq!(carry, Carry::All { found: 2 });
    assert_eq!(*asked.borrow(), [["work".to_owned()]]);
}

/// **A runner made before the mark is not copied from by a look** (#10753), as its sign-ins are not:
/// a chat may have run there without the sandbox, and nothing would say so.
#[test]
fn a_runner_made_before_the_mark_has_nothing_carried_by_a_look() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_since_the_mark(config.path(), &fake, 2);
    fake.set("version", "purlis 0.4.1 (release profile)\n");

    let carry = carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap();

    assert!(
        matches!(&carry, Carry::Kept(kept) if kept.rule == Some(NoCarry::WithoutTheSandbox)),
        "{carry:?}"
    );
    assert!(!fake.file("log").contains("target=/to"));
}

/// **A sign-in on the pool while the conversations are copied changes nothing of the copy**
/// (#10753): it is noted on the rows, and neither runner is another for it.
#[test]
fn a_sign_in_noted_during_a_carry_does_not_undo_it() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_since_the_mark(config.path(), &fake, 0);
    fake.set(
        "conversations",
        "left profile work 0b5e\nconversations 1 1 0\n",
    );
    let keeps = |_: &[String]| {
        let locked = runners::lock(config.path());
        for name in [
            "first".to_owned(),
            runners::runner_for(config.path(), "first")
                .unwrap()
                .name()
                .to_owned(),
        ] {
            runners::note_locked(
                config.path(),
                &name,
                |kept| kept.sign_in_again = vec!["work".to_owned()],
                &locked,
            )
            .unwrap();
        }
        fake.set("conversations", "conversations 1 0 0\n");
        true
    };

    let carry = carry_conversations(
        config.path(),
        &fake.docker(),
        "first",
        &Carrying {
            keeps: &keeps,
            ..AS_A_LOOK
        },
    )
    .unwrap();

    assert_eq!(carry, Carry::All { found: 1 });
}

/// **Nothing is copied from under a chat** (#10753), and a runner held for a stop whose home holds
/// no conversation stays the person's.
#[test]
fn a_carry_stops_at_a_chat_that_runs_and_never_lets_an_empty_hold_go() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_since_the_mark(config.path(), &fake, 1);
    hold(config.path(), "first").unwrap();
    let runs_one = Carrying {
        runs_none: &|| Err("1 chat still runs".to_owned()),
        ..AS_A_LOOK
    };

    carry_conversations(config.path(), &fake.docker(), "first", &runs_one).unwrap_err();
    assert!(!fake.file("log").contains("target=/to"));
    assert!(first_kept(config.path()).held);

    fake.set("conversations", "conversations 0 0 0\n");
    let carry = carry_conversations(config.path(), &fake.docker(), "first", &AS_A_LOOK).unwrap();
    assert!(matches!(carry, Carry::Kept(_)), "{carry:?}");
    assert!(first_kept(config.path()).held);
}

/// **Bringing back is for a held runner alone**, and only once none of its conversations is left
/// behind is it removed, with its home; one left keeps it held.
#[test]
fn a_held_runner_goes_once_its_conversations_are_all_brought_back() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);
    let stopped = fake.file("inspect");
    // Running as it was when its drain began: only it can say what it runs, so it is not held.
    fake.set("inspect", &inspected_ours().to_string());

    let refused = bring_back(config.path(), &fake.docker(), "first", None).unwrap_err();
    assert!(refused.to_string().contains("held"), "{refused}");

    fake.set("inspect", &stopped);
    hold(config.path(), "first").unwrap();
    fake.set("conversations", "conversations 2 1 0\n");
    let brought = bring_back(config.path(), &fake.docker(), "first", None).unwrap();
    assert_eq!((brought.found, brought.left), (2, 1));
    assert!(brought.removed.is_none());
    assert_eq!(brought.no_place, Vec::<String>::new());
    assert!(
        runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
    let into = fake.file("log");
    let into = into
        .lines()
        .find(|line| line.contains("target=/to"))
        .expect(&into);
    assert!(
        into.contains("first-fedcba98-19f34e7e-home,target=/to"),
        "{into}"
    );

    fake.set("conversations", "conversations 2 0 0\n");
    let brought = bring_back(config.path(), &fake.docker(), "first", None).unwrap();
    assert!(brought.removed.is_some_and(|removed| removed.forgotten));
    assert!(runners::named(config.path(), "first").unwrap().is_none());
}

/// A pool `first` with two older runners, both stopped in Docker, and a home for each of its three:
/// `first`, the newer older one and the pool's runner now. The one chat, [`THE_CHAT`], is in the
/// first's home with one turn, and in the newer one's with the turns `newer_holds`.
#[cfg(unix)]
struct TwoOlder {
    config: tempfile::TempDir,
    fake: FakeDocker,
    newer: String,
    homes: [tempfile::TempDir; 3],
}

#[cfg(unix)]
const THE_CHAT: &str =
    ".local/share/purlis/profiles/work/config/projects/-home-purlis-p/0b5e.jsonl";

/// The id of the newer older runner's container: what was carried is kept by it.
#[cfg(unix)]
const NEWER_ID: &str = "2eee0000000000000000000000000000000000000000000000000000000000bb";

#[cfg(unix)]
impl TwoOlder {
    fn new(newer_holds: Option<&str>) -> TwoOlder {
        let config = tempfile::tempdir().unwrap();
        let fake = a_docker(&runner_answers());
        let newer = a_pool_draining_since_the_mark(config.path(), &fake);
        let newest = NEW.replace("fedcba98", "aaaaaaaa");
        let image = crate::dockerpool::Image::pinned(&newest).unwrap();
        let now = crate::dockerpool::successor_name("first", &image);
        let answers = Pinned {
            device: "01JB0RUNNER0000000000000002".into(),
            ..successor_answers()
        };
        makes(&fake, &now, &newest, &answers);
        follow(config.path(), &fake.docker(), "first", &image, &desktop()).unwrap();
        // Made since the mark: a look carries from no other.
        runners::note_locked(
            config.path(),
            &newer,
            |kept| {
                kept.made.container = crate::dockerpool::ContainerId::new(NEWER_ID).unwrap();
                kept.engine = Some("engine-a".to_owned());
                kept.home_created = Some(HOME_CREATED.to_owned());
            },
            &runners::lock(config.path()),
        )
        .unwrap();
        hold(config.path(), "first").unwrap();
        let homes = [0, 1, 2].map(|_| tempfile::tempdir().unwrap());
        // Each runner keeps the chat's profile, so its conversation has a place on each.
        for home in &homes {
            let profile = home.path().join(".local/share/purlis/profiles/work/config");
            std::fs::create_dir_all(profile).unwrap();
        }
        for (home, turns) in homes.iter().zip([Some("one\n"), newer_holds]) {
            let Some(turns) = turns else { continue };
            let at = home.path().join(THE_CHAT);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, turns).unwrap();
        }
        let volumes =
            ["first", &newer, &now].map(|name| format!("purlis-runner-{name}-19f34e7e-home"));
        fake.has_homes(&[0, 1, 2].map(|at| (volumes[at].as_str(), homes[at].path())));
        TwoOlder {
            config,
            fake,
            newer,
            homes,
        }
    }

    /// Docker answers for the older runner `name`, stopped, from now on, and its log is emptied.
    fn answers_for(&self, name: &str) {
        let (image, id) = if name == "first" {
            (IMAGE_OF_FIRST, ID)
        } else {
            (NEW, NEWER_ID)
        };
        makes(&self.fake, name, image, &successor_answers());
        let mut inspect: serde_json::Value =
            serde_json::from_str(&self.fake.file("inspect")).unwrap();
        inspect[0]["Id"] = id.into();
        inspect[0]["State"]["Running"] = false.into();
        inspect[0]["State"]["FinishedAt"] = "2026-11-01T00:00:00Z".into();
        self.fake.set("inspect", &inspect.to_string());
        self.fake.set("containers", &format!("{id}\n"));
        self.fake.set("log", "");
    }

    /// **Bring back conversations** pressed on the older runner `name`.
    fn pressed(&self, name: &str) -> Result<BroughtBack, Refused> {
        self.answers_for(name);
        bring_back(self.config.path(), &self.fake.docker(), name, None)
    }

    /// What a look carries of the older runner `name`.
    fn looked(&self, name: &str) -> Carry {
        self.answers_for(name);
        carry_conversations(self.config.path(), &self.fake.docker(), name, &AS_A_LOOK).unwrap()
    }

    /// The newer older runner's state in Docker is `state` from now on.
    fn newer_is(&self, state: serde_json::Value) {
        self.answers_for(&self.newer);
        let mut inspect: serde_json::Value =
            serde_json::from_str(&self.fake.file("inspect")).unwrap();
        inspect[0]["State"] = state;
        self.fake.set("inspect", &inspect.to_string());
    }

    /// The press on the earlier runner is refused for the newer one, and nothing is copied.
    fn waits_for_the_newer(&self) {
        let before = self.turns_now();
        let refused = self.pressed("first").unwrap_err().to_string();
        assert!(refused.contains(&self.newer), "{refused}");
        assert_eq!(self.turns_now(), before);
    }

    /// The chat's turns on the pool's runner.
    fn turns_now(&self) -> Option<String> {
        std::fs::read_to_string(self.homes[2].path().join(THE_CHAT)).ok()
    }
}

/// **Bring back on an earlier older runner never puts an old copy of a chat first** (#10831): with
/// the same chat on two older runners of a pool, the press on the earlier is refused, naming the
/// newer, by the rule a look waits by, and nothing is stopped or copied. Once the newer one's
/// conversations are back, the earlier one's come too, and the chat's later turns are still there.
#[cfg(unix)]
#[test]
fn bringing_back_from_an_earlier_runner_waits_for_a_newer_ones_later_turns() {
    let two = TwoOlder::new(Some("one\ntwo\n"));
    hold(two.config.path(), &two.newer).unwrap();

    let pressed = two.pressed("first");

    assert_eq!(two.turns_now(), None, "the old copy is not put first");
    let refused = pressed.unwrap_err().to_string();
    assert!(refused.contains(&two.newer), "{refused}");
    let log = two.fake.file("log");
    for never in ["container stop", "target=/to", "container rm", "volume rm"] {
        assert!(!log.contains(never), "{never} in {log}");
    }
    assert!(first_kept(two.config.path()).held);
    let look = two.looked("first");
    assert!(
        matches!(&look, Carry::Waits(why) if *why == refused),
        "one rule: {look:?}, {refused}"
    );

    for name in [two.newer.as_str(), "first"] {
        let brought = two.pressed(name).unwrap();
        assert_eq!((brought.found, brought.left), (1, 0), "{name}");
        assert_eq!(two.turns_now().as_deref(), Some("one\ntwo\n"), "{name}");
        assert!(
            runners::named(two.config.path(), name).unwrap().is_none(),
            "{name}"
        );
    }
}

/// **The refusal says what the person can do with the newer runner** (#10831), as it may be stuck
/// itself: one held is brought back or discarded, and one not held, which may not answer or may not
/// be checked, is let go or removed.
#[cfg(unix)]
#[test]
fn a_press_refused_for_a_newer_runner_says_what_to_do_with_that_one() {
    let two = TwoOlder::new(Some("one\ntwo\n"));

    let not_held = two.pressed("first").unwrap_err().to_string();
    hold(two.config.path(), &two.newer).unwrap();
    let held = two.pressed("first").unwrap_err().to_string();

    assert!(
        not_held.contains("let it go in Devices") && not_held.contains("Settings › Pools"),
        "{not_held}"
    );
    assert!(
        held.contains("bring them back or discard them in Devices"),
        "{held}"
    );
}

/// **A newer runner with nothing left to carry keeps no earlier one waiting** (#10831), though it is
/// still there, as one kept for work no fetch brings or not checked is: a look carried its
/// conversations, or found none.
#[cfg(unix)]
#[test]
fn a_newer_runner_whose_conversations_are_carried_blocks_no_press_and_no_look() {
    for (newer_holds, found, then) in [(Some("one\ntwo\n"), 1, "one\ntwo\n"), (None, 0, "one\n")] {
        for press in [true, false] {
            let two = TwoOlder::new(newer_holds);
            assert!(two.pressed("first").is_err(), "not looked at yet");
            assert_eq!(two.looked(&two.newer), Carry::All { found });

            if press {
                assert_eq!(two.pressed("first").unwrap().left, 0);
            } else {
                assert_eq!(two.looked("first"), Carry::All { found: 1 });
            }

            assert_eq!(two.turns_now().as_deref(), Some(then));
            assert!(
                runners::named(two.config.path(), &two.newer)
                    .unwrap()
                    .is_some()
            );
        }
    }
}

/// **A newer older runner of another pool keeps no press waiting** (#10831): a chat's later turns
/// are only ever on a runner of its own pool.
#[cfg(unix)]
#[test]
fn bringing_back_waits_for_no_runner_of_another_pool() {
    let two = TwoOlder::new(Some("one\ntwo\n"));
    runners::note_locked(
        two.config.path(),
        &two.newer,
        |kept| kept.of = Some("other".to_owned()),
        &runners::lock(two.config.path()),
    )
    .unwrap();

    assert_eq!(two.pressed("first").unwrap().left, 0);

    assert_eq!(two.turns_now().as_deref(), Some("one\n"));
}

/// **A newer runner carried once goes first again when it is held, or when a later carry leaves
/// something** (#10831): what was noted of it then no longer says that nothing is only there.
#[cfg(unix)]
#[test]
fn a_newer_runner_carried_once_goes_first_again_when_held_or_when_some_is_left() {
    let held = TwoOlder::new(Some("one\ntwo\n"));
    assert_eq!(held.looked(&held.newer), Carry::All { found: 1 });
    hold(held.config.path(), &held.newer).unwrap();
    held.waits_for_the_newer();

    let left = TwoOlder::new(Some("one\ntwo\n"));
    assert_eq!(left.looked(&left.newer), Carry::All { found: 1 });
    // It ran again since, and its chat's file went on.
    std::fs::write(left.homes[1].path().join(THE_CHAT), "one\ntwo\nthree\n").unwrap();
    left.newer_is(serde_json::json!({ "Running": false, "FinishedAt": "2026-11-02T00:00:00Z" }));
    let not_held = Carrying {
        hold: false,
        ..AS_A_LOOK
    };
    let carry = carry_conversations(
        left.config.path(),
        &left.fake.docker(),
        &left.newer,
        &not_held,
    )
    .unwrap();
    assert!(matches!(carry, Carry::Kept(_)), "{carry:?}");
    left.waits_for_the_newer();
}

/// **An empty home of a newer runner that runs is not taken as carried** (#10831): a chat on it may
/// not have written its first turn yet.
#[cfg(unix)]
#[test]
fn a_newer_runner_that_runs_with_an_empty_home_is_not_taken_as_carried() {
    let two = TwoOlder::new(None);
    two.newer_is(serde_json::json!({ "Running": true }));
    let carry = carry_conversations(
        two.config.path(),
        &two.fake.docker(),
        &two.newer,
        &AS_A_LOOK,
    )
    .unwrap();
    assert_eq!(carry, Carry::All { found: 0 });

    two.waits_for_the_newer();
}

/// **Nothing is brought back from or to a runner a chat ran on without the sandbox**, as no
/// sign-in is carried: the press is refused, and the runner stays held.
#[test]
fn nothing_is_brought_back_across_a_runner_that_ran_without_the_sandbox() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 2);
    hold(config.path(), "first").unwrap();
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    crate::runnertaint::mark(config.path(), &kept.made.container).unwrap();

    let refused = bring_back(config.path(), &fake.docker(), "first", None).unwrap_err();

    assert!(
        refused.to_string().contains("without the sandbox"),
        "{refused}"
    );
    assert!(
        !fake.file("log").contains("target=/to"),
        "{}",
        fake.file("log")
    );
    assert!(
        runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
}

/// **Bring back never removes a home that holds no conversation**, as a runner a stop during its
/// drain held may: what is in it goes only by Discard, asked twice.
#[test]
fn bringing_back_from_a_home_with_no_conversation_removes_nothing() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 0);
    hold(config.path(), "first").unwrap();

    let refused = bring_back(config.path(), &fake.docker(), "first", None).unwrap_err();

    assert!(refused.to_string().contains("no conversation"), "{refused}");
    assert!(
        runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
    assert!(
        !fake.file("log").contains("volume rm"),
        "{}",
        fake.file("log")
    );
}

/// **A held runner a link started again is stopped before its conversations are copied**, so
/// none changes under the copy and none is cut short by the removal after it.
#[test]
fn a_held_runner_that_runs_again_is_stopped_before_its_conversations_come_back() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config.path(), &fake, 1);
    hold(config.path(), "first").unwrap();
    fake.set("inspect", &inspected_ours().to_string());
    fake.set("conversations", "conversations 1 0 0\n");

    bring_back(config.path(), &fake.docker(), "first", None).unwrap();

    let log = fake.file("log");
    let stopped = log.find(&format!("container stop {ID}")).expect(&log);
    let copied = log.find("target=/to").expect(&log);
    assert!(stopped < copied, "{log}");
}

#[test]
fn fetch_back_asks_a_workspace_following_the_projects_pool_only_once_it_ran_there() {
    let config = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let plane = plane.path();
    for workspace in ["ide", "web", "docs", "named"] {
        std::fs::create_dir_all(plane.join("workspaces").join(workspace)).unwrap();
    }
    let on = |workspace: &str| crate::machine::ChatOnPool {
        pool: "first".to_owned(),
        workspace: workspace.to_owned(),
        runner: None,
        rest: Default::default(),
    };
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store
            .set_project_chats_run_on(plane, Some("first"))
            .unwrap();
        store
            .set_chats_run_on(plane, "named", Some("second"))
            .unwrap();
        // A chat of `ide` runs on the pool now, and one of `web` ran there and ended.
        store.keep_chat_on_pool(plane, 1, on("ide"));
        store.keep_chat_on_pool(plane, 2, on("web"));
        store.leave_chat_on_pool(plane, 2);
    })
    .unwrap();
    // `docs` follows the project too, and never ran a chat there.
    assert_eq!(
        workspaces_to_fetch(config.path(), plane),
        [
            ("first".to_owned(), vec!["ide".to_owned(), "web".to_owned()]),
            ("second".to_owned(), vec!["named".to_owned()]),
        ]
        .into()
    );
    // Once `web`'s branches came back, nothing more of it is owed from there.
    crate::machine::update(config.path(), |store| {
        store.branches_fetched(plane, "first", "web");
    })
    .unwrap();
    assert_eq!(
        workspaces_to_fetch(config.path(), plane)["first"],
        vec!["ide".to_owned()]
    );
}

#[test]
fn a_first_chat_on_a_pool_is_one_nothing_of_the_workspace_has_run_or_come_back_from() {
    let config = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let plane = plane.path();
    let a_clone = |workspace: &str, clone: &str| {
        let at = plane.join("workspaces").join(workspace).join(clone);
        std::fs::create_dir_all(&at).unwrap();
        let git = move |args: &[&str]| {
            let done = crate::testgit::run(&at, args);
            assert!(done.ok(), "git {args:?} failed: {done:?}");
        };
        git(&["init", "-q", "-b", "main", "."]);
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "one",
        ]);
        git
    };
    let _ide = a_clone("ide", "web");
    let app = a_clone("app", "api");
    std::fs::create_dir_all(plane.join("workspaces").join("notes")).unwrap();
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            1,
            crate::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: None,
                rest: Default::default(),
            },
        );
    })
    .unwrap();
    // What came back from a pool's runner stays in the clone once nothing is owed.
    app(&["update-ref", "refs/remotes/second/main", "HEAD"]);
    let pools = ["first".to_owned(), "second".to_owned()];
    let run_on = |workspace| pools_run_on(config.path(), plane, workspace, &pools);
    assert_eq!(run_on("ide"), ["first"], "a chat of it is kept there");
    assert_eq!(
        run_on("app"),
        ["second"],
        "its branches came back from there"
    );
    // A workspace with no clone has nothing to send, so no chat of it is a first anywhere.
    assert_eq!(run_on("notes"), ["first", "second"]);
}

/// **What a draining runner holds that no fetch brings** (ruled 2026-11-07): each project it keeps
/// is found here by its id among the projects this machine knows, and the runner's every
/// repository is proved home against that folder, as a fresh runner's is.
mod left_beyond_a_fetch {
    use std::path::{Path, PathBuf};

    use crate::codelink::held::repos_held;

    const PROJECT: &str = "01J9PRJCT00000000000000000";

    fn git(dir: &Path, args: &[&str]) -> String {
        let done = crate::testgit::run(dir, args);
        assert!(done.ok(), "git {args:?} failed: {done:?}");
        done.out.trim().to_owned()
    }

    fn commit(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", file]);
        git(
            dir,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                text,
            ],
        );
    }

    fn init(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main", "."]);
    }

    /// A draining runner keeping project [`PROJECT`] with a clone `workspaces/app/web`, and this
    /// machine's folder of that project, which it knows, holding all of it.
    struct World {
        _dir: tempfile::TempDir,
        config: PathBuf,
        projects: PathBuf,
        runner: PathBuf,
        here: PathBuf,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().canonicalize().unwrap();
            let projects = top.join("runner/projects");
            let runner = projects.join(PROJECT);
            init(&runner);
            std::fs::write(runner.join(".gitignore"), "workspaces/\n").unwrap();
            commit(&runner, ".gitignore", "workspaces/\n");
            commit(
                &runner,
                "charter.toml",
                &format!("[project]\nid = \"{PROJECT}\"\n"),
            );
            let web = runner.join("workspaces/app/web");
            init(&web);
            commit(&web, "index.html", "web\n");
            let here = top.join("alpha");
            git(&top, &["clone", "-q", runner.to_str().unwrap(), "alpha"]);
            let app = here.join("workspaces/app");
            std::fs::create_dir_all(&app).unwrap();
            git(&app, &["clone", "-q", web.to_str().unwrap(), "web"]);
            let config = top.join("config");
            std::fs::create_dir_all(&config).unwrap();
            crate::machine::update(&config, |store| store.remember(&here, 1)).unwrap();
            World {
                _dir: dir,
                config,
                projects,
                runner,
                here,
            }
        }

        fn web(&self) -> PathBuf {
            self.runner.join("workspaces/app/web")
        }

        fn left(&self) -> Vec<String> {
            let (held, unread) = repos_held(&self.projects);
            super::left_beyond_a_fetch(&self.config, &held, &unread).unwrap()
        }
    }

    fn says(left: &[String], words: &str) -> bool {
        left.iter().any(|one| one.contains(words))
    }

    #[test]
    fn a_draining_runner_whose_every_commit_is_in_its_project_here_leaves_nothing() {
        assert_eq!(World::new().left(), Vec::<String>::new());
    }

    #[test]
    fn a_stash_on_a_draining_runner_is_left_and_names_its_project() {
        let world = World::new();
        std::fs::write(world.web().join("index.html"), "stashed\n").unwrap();
        git(
            &world.web(),
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "stash",
                "-q",
            ],
        );

        let left = world.left();

        assert!(says(&left, "refs/stash"), "{left:?}");
        assert!(says(&left, "alpha"), "{left:?}");
    }

    #[test]
    fn a_commit_on_no_branch_on_a_draining_runner_is_left() {
        let world = World::new();
        git(&world.web(), &["checkout", "-q", "--detach"]);
        commit(&world.web(), "index.html", "detached\n");

        let left = world.left();

        assert!(says(&left, "HEAD"), "{left:?}");
    }

    #[test]
    fn a_clone_made_on_a_draining_runner_and_not_here_is_left() {
        let world = World::new();
        let api = world.runner.join("workspaces/app/api");
        init(&api);
        commit(&api, "main.rs", "fn main() {}\n");

        let left = world.left();

        assert!(says(&left, "workspaces/app/api"), "{left:?}");
    }

    #[test]
    fn a_clone_removed_here_is_left_on_a_draining_runner() {
        let world = World::new();
        std::fs::remove_dir_all(world.here.join("workspaces/app/web")).unwrap();

        let left = world.left();

        assert!(says(&left, "workspaces/app/web"), "{left:?}");
    }

    #[test]
    fn the_work_of_a_workspace_renamed_here_is_left_on_a_draining_runner() {
        let world = World::new();
        std::fs::rename(
            world.here.join("workspaces/app"),
            world.here.join("workspaces/apps"),
        )
        .unwrap();
        commit(&world.web(), "index.html", "after the rename\n");

        let left = world.left();

        assert!(says(&left, "workspaces/app/web"), "{left:?}");
    }

    #[test]
    fn the_work_of_a_project_this_machine_no_longer_knows_is_left() {
        let world = World::new();
        crate::machine::update(&world.config, |store| {
            store.forget(&world.here);
        })
        .unwrap();

        let left = world.left();

        assert!(says(&left, PROJECT), "{left:?}");
    }

    #[test]
    fn a_project_with_two_folders_here_needs_its_work_in_only_one() {
        let world = World::new();
        let other = world.here.with_file_name("beta");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(
            other.join("charter.toml"),
            format!("[project]\nid = \"{PROJECT}\"\n"),
        )
        .unwrap();
        crate::machine::update(&world.config, |store| store.remember(&other, 2)).unwrap();

        assert_eq!(world.left(), Vec::<String>::new());
    }

    #[test]
    fn a_project_whose_folder_is_no_repository_is_proved_by_its_clones_alone() {
        let world = World::new();
        std::fs::remove_dir_all(world.runner.join(".git")).unwrap();
        std::fs::remove_dir_all(world.here.join(".git")).unwrap();

        assert_eq!(world.left(), Vec::<String>::new());

        commit(&world.web(), "index.html", "only on the runner\n");
        let left = world.left();
        assert!(says(&left, "refs/heads/main"), "{left:?}");
    }

    /// What the branch `main` of the runner's clone `web` is at, recorded as fetched from it.
    fn fetched_once(world: &World) -> String {
        let tip = git(&world.web(), &["rev-parse", "HEAD"]);
        crate::tipsfetched::record(&world.config, PROJECT, std::slice::from_ref(&tip)).unwrap();
        tip
    }

    #[test]
    fn a_branch_fetched_once_and_squashed_here_since_is_not_left() {
        let world = World::new();
        commit(&world.web(), "index.html", "squashed here since\n");
        assert!(says(&world.left(), "refs/heads/main"), "not yet fetched");

        fetched_once(&world);

        assert_eq!(world.left(), Vec::<String>::new());
    }

    #[test]
    fn a_branch_moved_on_the_runner_after_its_fetch_is_left() {
        let world = World::new();
        commit(&world.web(), "index.html", "fetched\n");
        fetched_once(&world);
        commit(&world.web(), "index.html", "after the fetch\n");

        let left = world.left();

        assert!(says(&left, "refs/heads/main"), "{left:?}");
    }

    #[test]
    fn the_work_of_a_workspace_renamed_here_and_fetched_once_is_not_left() {
        let world = World::new();
        std::fs::rename(
            world.here.join("workspaces/app"),
            world.here.join("workspaces/apps"),
        )
        .unwrap();
        commit(&world.web(), "index.html", "after the rename\n");

        fetched_once(&world);

        assert_eq!(world.left(), Vec::<String>::new());
    }

    #[test]
    fn a_stash_is_left_though_its_branch_was_fetched_once() {
        let world = World::new();
        commit(&world.web(), "index.html", "fetched\n");
        fetched_once(&world);
        std::fs::write(world.web().join("index.html"), "stashed\n").unwrap();
        git(
            &world.web(),
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "stash",
                "-q",
            ],
        );

        let left = world.left();

        assert!(says(&left, "refs/stash"), "{left:?}");
    }

    #[test]
    fn a_tip_fetched_into_another_project_does_not_count() {
        let world = World::new();
        commit(&world.web(), "index.html", "only on the runner\n");
        let tip = git(&world.web(), &["rev-parse", "HEAD"]);
        crate::tipsfetched::record(&world.config, "01J9PRJCT00000000000000001", &[tip]).unwrap();

        let left = world.left();

        assert!(says(&left, "refs/heads/main"), "{left:?}");
    }

    #[test]
    fn what_the_runner_could_not_look_through_is_left() {
        let world = World::new();
        let (held, _) = repos_held(&world.projects);

        let left =
            super::left_beyond_a_fetch(&world.config, &held, &["a folder ran out".to_owned()])
                .unwrap();

        assert!(says(&left, "a folder ran out"), "{left:?}");
    }
}

/// **Where the machine store can't be read, a start in a workspace is refused** (ruled
/// 2026-11-08): where its chats run is not known, so none runs on this machine in a pool's place.
/// The refusal names the file and what to do.
#[test]
fn a_start_in_a_workspace_is_refused_while_the_machine_store_cannot_be_read() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    let store = crate::machine::file(config.path());
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    let elsewhere = config.path().join("elsewhere.json");
    std::fs::write(&elsewhere, "{}").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &store).unwrap();

    let refused = chat_place(config.path(), plane, Some("app"), None).unwrap_err();

    assert!(refused.contains(&store.display().to_string()), "{refused}");
    assert!(refused.contains("Where this chat runs"), "{refused}");
    let here = crate::machine::StartChoice::ThisMachine;
    assert!(chat_place(config.path(), plane, Some("app"), Some(&here)).is_ok());
    assert!(chat_place(config.path(), plane, None, None).is_ok());
}

/// Pool `first`, as `config` keeps it, made a pool on another machine (#6270): its row names a
/// route and a pin, as Connect keeps them.
fn on_another_machine(config: &Path) {
    let file = crate::machine::dir(config).join(crate::machine::RUNNERS_FILE);
    let mut held: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let row = &mut held["pools"][0];
    row["kind"] = "remote-docker".into();
    row["route"] = "ssh://me@build-box/var/run/docker.sock".into();
    row["pin"] = serde_json::json!({
        "hostKey": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
        "engine": "engine-b",
    });
    std::fs::write(&file, held.to_string()).unwrap();
    assert!(runners::pools(config).unwrap()[0].on_another_machine());
}

/// **On another machine, once its new engine is trusted, the runner is made again on it**
/// (#6270, ADR 0123 §3): the person trusted the engine Docker now reaches there, so the runner
/// made on the one trusted before is made again here, and the old one is left where it is,
/// remembered as left behind. Nothing of it is read or removed on the new engine.
#[test]
fn a_pool_on_another_machine_makes_its_runner_again_on_the_engine_trusted_now() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = removed_with_its_making_kept(config.path(), &fake, &ours);
    on_another_machine(config.path());
    fake.set("engine", "engine-b\n");

    let again = make_again_here(config.path(), &fake, &ours).unwrap();

    assert_eq!(again.old_home, OldHome::Elsewhere);
    assert!(
        !again.sign_ins_kept,
        "nothing is carried from another engine"
    );
    assert_eq!(again.kept.name(), AGAIN_NAMED);
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        AGAIN_NAMED
    );
    let log = fake.file("log");
    assert!(!log.contains("target=/to"), "nothing carried: {log}");
    assert!(
        !log.contains(&format!("rm --force {}", old.made.container.as_str())),
        "nothing removed on the new engine: {log}"
    );
    let left = runners::left::read(config.path()).unwrap();
    assert_eq!(left.len(), 1, "the old one is remembered as left behind");
}

/// **A pool whose machine is no longer trusted is removed by forgetting it here** (#6270, ADR
/// 0123 §3): nothing is sent to a machine whose pin doesn't hold, so its runner's container and
/// home stay there, and the words say what they are and how to remove them on it.
#[test]
fn a_pool_on_a_machine_no_longer_trusted_is_forgotten_here_and_nothing_is_sent_there() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let kept = a_pool_added(config.path(), &fake, &ours);
    on_another_machine(config.path());
    std::fs::write(fake.file_path("log"), "").unwrap();

    let left = LeftThere::all_said(&forget_untrusted(config.path(), "first").unwrap());

    assert_eq!(fake.file("log"), "", "nothing was run");
    assert!(left.contains("build-box"), "{left}");
    assert!(
        left.contains(&format!(
            "docker container rm --force {}",
            kept.made.container.as_str()
        )),
        "{left}"
    );
    assert!(
        left.contains(&format!(
            "docker volume rm --force {}",
            kept.made.runner.volume()
        )),
        "{left}"
    );
    assert!(runners::runner_for(config.path(), "first").is_err());
    assert!(runners::pools(config.path()).unwrap().is_empty());
}

/// **A pool forgotten here says its machine still lists this one as its runner's peer** (Remove of
/// a pool whose machine doesn't answer): the peer is kept in the runner's home, so it goes with
/// the home volume the words already say how to remove.
#[test]
fn a_pool_forgotten_here_says_its_machine_still_lists_this_one_as_its_runners_peer() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &desktop());
    on_another_machine(config.path());

    let left = LeftThere::all_said(&forget_untrusted(config.path(), "first").unwrap());

    assert!(
        left.contains("build-box still lists this machine as the runner's peer"),
        "{left}"
    );
}

#[test]
fn a_pool_on_this_machine_is_never_only_forgotten() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &desktop());
    assert!(forget_untrusted(config.path(), "first").is_err());
    assert_eq!(runners::pools(config.path()).unwrap().len(), 1);
}

/// A key change of pool `pool` on build-box, as a refused run would have found it.
fn key_changed_of(pool: &str) -> crate::poolsetup::pinchange::PinChange {
    crate::poolsetup::pinchange::PinChange {
        pool: pool.to_owned(),
        host: "build-box".to_owned(),
        what: crate::poolsetup::pinchange::Changed::Key,
        pinned: "SHA256:pinned".to_owned(),
        now: "SHA256:now".to_owned(),
        title: format!("Pool {pool}: build-box shows a different key"),
        said: format!("Pool {pool}: build-box shows a different key than the one you trusted."),
    }
}

/// **Remove on a machine whose key changed and that is now unreachable still forgets the pool**
/// (#6270, review of #6553): whether it is forgotten is decided from the change already found, so
/// Remove contacts nothing, and works when the machine no longer answers at all.
#[test]
fn a_pool_whose_key_changed_is_forgotten_from_what_was_found_even_once_its_machine_is_unreachable()
{
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    let kept = a_pool_added(config.path(), &fake, &desktop());
    on_another_machine(config.path());
    // build-box answers nothing now: no name of it resolves, and no Docker is handed in to reach.
    std::fs::write(fake.file_path("log"), "").unwrap();

    let left = LeftThere::all_said(
        &forget_where_untrusted(config.path(), "first", true, &[key_changed_of("first")])
            .expect("a change was found of it")
            .unwrap(),
    );

    assert_eq!(fake.file("log"), "", "nothing was run");
    assert!(
        left.contains(&format!(
            "docker container rm --force {}",
            kept.made.container.as_str()
        )),
        "{left}"
    );
    assert!(runners::pools(config.path()).unwrap().is_empty());
}

/// Where no change was found of the pool, Remove is the usual one, and nothing is forgotten here.
#[test]
fn a_pool_with_no_change_found_is_left_to_the_usual_remove() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &desktop());
    on_another_machine(config.path());

    assert!(
        forget_where_untrusted(config.path(), "first", true, &[key_changed_of("other")]).is_none()
    );
    assert_eq!(runners::pools(config.path()).unwrap().len(), 1);
}

/// Where the person was not told the pool is only forgotten, nothing is: the row had not said so.
#[test]
fn a_pool_whose_key_changed_is_not_forgotten_where_the_person_was_not_told_so() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &desktop());
    on_another_machine(config.path());

    let refused = forget_where_untrusted(config.path(), "first", false, &[key_changed_of("first")])
        .expect("a change was found of it")
        .unwrap_err();

    assert!(
        refused.to_string().contains("nothing was removed"),
        "{refused}"
    );
    assert_eq!(runners::pools(config.path()).unwrap().len(), 1);
}

/// **Two desktops on one engine each make a runner of a pool** (#7192): the pool's runner is made
/// under this desktop's tag, so another desktop's of the same pool is a name of its own.
#[test]
fn adding_a_pool_makes_its_runner_under_this_desktops_tag() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let tag = crate::dockerpool::device_tag(&ours.device);
    named_as(&fake, &format!("first-{tag}"));
    let kept = a_pool_added(config.path(), &fake, &ours);
    assert_eq!(kept.made.runner.tag(), Some(tag.as_str()));
    assert_eq!(kept.name(), "first");
    let log = fake.file("log");
    assert!(
        log.contains(&format!("--name purlis-runner-first-{tag} ")),
        "{log}"
    );
}

/// What the fake engine prints for a runner made under `container_suffix`'s name.
fn named_as(fake: &FakeDocker, container_suffix: &str) {
    let mut inspect = inspected_ours();
    inspect[0]["Name"] = format!("/purlis-runner-{container_suffix}").into();
    inspect[0]["Mounts"][0]["Name"] = format!("purlis-runner-{container_suffix}-home").into();
    fake.set("inspect", &inspect.to_string());
    fake.set(
        "volume",
        &serde_json::json!([{
            "Name": format!("purlis-runner-{container_suffix}-home"),
            "Driver": "local",
            "Options": null,
            "Labels": null
        }])
        .to_string(),
    );
}

/// A runner kept under the name it was made with, before names carried a tag.
fn kept_before_tags(config: &Path, fake: &FakeDocker) -> Kept {
    let ours = desktop();
    let kept = a_pool_added(config, fake, &ours);
    let locked = runners::lock(config);
    runners::note_locked(
        config,
        kept.name(),
        |row| row.made.runner = row.made.runner.clone().named_as_kept(None, None),
        &locked,
    )
    .unwrap();
    runners::named(config, "first").unwrap().unwrap()
}

/// **A runner under the old name is adopted at its next link** (#7192): its container is renamed
/// and the row keeps the new name and the volume it has.
#[test]
fn a_runner_kept_under_the_old_name_is_adopted_at_its_next_link() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = kept_before_tags(config.path(), &fake);
    let label = runners::desktop_label(config.path());
    fake.set(
        "containers-full",
        &format!(
            "{} purlis-runner-first {label}\n",
            crate::dockerpool::tests::ID
        ),
    );
    let tag = crate::dockerpool::device_tag(&ours.device);

    let adopted = adopt_at_link(config.path(), &fake.docker(), &old, &ours.device).unwrap();
    assert_eq!(
        adopted.made.runner.container(),
        format!("purlis-runner-first-{tag}")
    );
    assert_eq!(adopted.made.runner.volume(), "purlis-runner-first-home");
    // Kept: the next look reads it as adopted and renames nothing again.
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert_eq!(kept.made, adopted.made);
    let again = adopt_at_link(config.path(), &fake.docker(), &old, &ours.device).unwrap();
    assert_eq!(again.made, adopted.made);
    let log = fake.file("log");
    assert_eq!(log.matches("container rename").count(), 1, "{log}");
}

#[test]
fn a_runner_another_desktop_adopted_first_is_not_adopted_and_stays_as_it_was_kept() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    let old = kept_before_tags(config.path(), &fake);
    // Another desktop renamed the container already.
    fake.set(
        "containers-full",
        &format!(
            "{} purlis-runner-first-4e5f6a7b theirs\n",
            crate::dockerpool::tests::ID
        ),
    );
    assert!(adopt_at_link(config.path(), &fake.docker(), &old, &ours.device).is_err());
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    assert_eq!(kept.made, old.made);
    assert!(!fake.file("log").contains("rename"), "{}", fake.file("log"));
}

/// **Pool status says how many runners belong to another desktop and touches none** (#7192):
/// those that carry another device's tag. Read once for the engine, whatever its pools.
#[test]
fn pool_status_says_how_many_runners_belong_to_another_desktop() {
    let fake = a_docker(&runner_answers());
    let mine = crate::dockerpool::device_tag(OURS);
    let theirs = crate::dockerpool::device_tag("01JA0ANOTHERDESKT00000000Z");
    let rows = |others: &[(&str, &str)]| {
        let mut text = format!(
            "{} purlis-runner-first-{mine} mine {mine} first\n",
            "a".repeat(64)
        );
        for (id, name) in others {
            text.push_str(&format!("{id} {name} mine {theirs} x\n"));
        }
        fake.set("containers-full", &text);
    };
    rows(&[]);
    assert_eq!(
        belonging_to_another_desktop(&fake.docker(), OURS).unwrap(),
        None
    );
    rows(&[("c".repeat(64).as_str(), "purlis-runner-first-4e5f6a7b")]);
    assert_eq!(
        belonging_to_another_desktop(&fake.docker(), OURS)
            .unwrap()
            .as_deref(),
        Some("1 runner belongs to another desktop")
    );
    rows(&[
        ("c".repeat(64).as_str(), "purlis-runner-first-4e5f6a7b"),
        ("d".repeat(64).as_str(), "purlis-runner-second-4e5f6a7b"),
    ]);
    let log_before = fake.file("log");
    assert_eq!(
        belonging_to_another_desktop(&fake.docker(), OURS)
            .unwrap()
            .as_deref(),
        Some("2 runners belong to another desktop")
    );
    let log = fake.file("log");
    assert_eq!(
        log.matches("container ls").count() - log_before.matches("container ls").count(),
        1,
        "{log}"
    );
    for changed in [" rm", "stop", "rename", "kill"] {
        assert!(!log.contains(changed), "{changed}: {log}");
    }
}

/// **Only a device label makes a runner another desktop's** (#7192): a runner with no label,
/// or with this desktop's own, that no kept row names is not counted.
#[test]
fn pool_status_counts_only_runners_that_carry_another_desktops_tag() {
    let fake = a_docker(&runner_answers());
    let mine = crate::dockerpool::device_tag(OURS);
    fake.set(
        "containers-full",
        &format!(
            "{} purlis-runner-first mine - first\n{} purlis-runner-first-{mine} mine {mine} first\n",
            "a".repeat(64),
            "c".repeat(64),
        ),
    );
    assert_eq!(
        belonging_to_another_desktop(&fake.docker(), OURS).unwrap(),
        None
    );
}

/// **Another desktop's untagged successor survives the sweep** (#7192): its container has the
/// old name and the desktop label this config path hashes to as well, and no row of this
/// desktop records it. It is left, its home with it, and said.
#[test]
fn another_desktops_untagged_successor_with_the_same_config_label_survives_the_sweep() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    let successor = crate::dockerpool::successor_name("first", &new_image);
    fake.set("containers", &format!("purlis-runner-{successor}\n"));
    fake.set(
        "containers-full",
        &format!(
            "{LEFT} purlis-runner-{successor} {}\n",
            runners::desktop_label(config.path())
        ),
    );
    fake.set("volumes", &format!("purlis-runner-{successor}-home\n"));
    let said = clear_leftovers_of(
        config.path(),
        &fake.docker(),
        &successor,
        Some(&ours.device),
    )
    .unwrap()
    .expect("what was left is said");
    assert!(
        said.contains(&format!("purlis-runner-{successor}")),
        "{said}"
    );
    let log = fake.file("log");
    for changed in ["container rm", "volume rm"] {
        assert!(!log.contains(changed), "{changed}: {log}");
    }
}

/// **The pools a project warms as it opens** (#7866, #7186 Q5): each pool reached over SSH that a
/// workspace of it runs its chats on, its own or the project's, and only while the person left
/// warming on. A pool on this machine has no forward, and one turned off waits for a chat.
#[test]
fn a_project_warms_each_pool_over_ssh_its_workspaces_run_on_unless_turned_off() {
    let config = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let plane = plane.path();
    for workspace in ["ide", "web", "here", "cold"] {
        std::fs::create_dir_all(plane.join("workspaces").join(workspace)).unwrap();
    }
    let remote = crate::runners::tests::remote_on;
    for (name, on) in [
        ("first", Some("one")),
        ("second", Some("two")),
        ("local", None),
    ] {
        let kept = pool(name, Set::default()).on(on.map(remote));
        crate::runners::record_pool(config.path(), &kept).unwrap();
    }
    let unused = pool("unused", Set::default()).on(Some(remote("three")));
    crate::runners::record_pool(config.path(), &unused).unwrap();
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store
            .set_project_chats_run_on(plane, Some("first"))
            .unwrap();
        store
            .set_chats_run_on(plane, "web", Some("second"))
            .unwrap();
        store
            .set_chats_run_on(plane, "here", Some("local"))
            .unwrap();
    })
    .unwrap();
    let names = |pools: Vec<crate::runners::Pool>| -> Vec<String> {
        pools.iter().map(|pool| pool.name().to_owned()).collect()
    };
    assert_eq!(
        names(to_warm_on_open(config.path(), plane)),
        ["first", "second"]
    );

    crate::runners::set_pool_warms_on_open(config.path(), "second", false).unwrap();
    assert_eq!(names(to_warm_on_open(config.path(), plane)), ["first"]);
    crate::runners::set_pool_warms_on_open(config.path(), "first", false).unwrap();
    assert_eq!(to_warm_on_open(config.path(), plane), Vec::new());
}

/// **A project this machine never opened warms nothing** (#7866): no pool is named for it.
#[test]
fn a_project_with_no_pool_named_warms_nothing() {
    let config = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let kept = pool("first", Set::default()).on(Some(crate::runners::tests::remote_on("one")));
    crate::runners::record_pool(config.path(), &kept).unwrap();
    assert_eq!(to_warm_on_open(config.path(), plane.path()), Vec::new());
}

/// `runners.json` under `config`, as this machine keeps it: pool `first` of one image, and its
/// runners named `runners`, each made beside the pool's after an update.
fn keep_runners_named(config: &std::path::Path, runners: &[&str]) {
    use std::os::unix::fs::PermissionsExt as _;
    const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let rows: Vec<serde_json::Value> = runners
        .iter()
        .map(|name| {
            serde_json::json!({
                "name": name,
                "pool": "docker",
                "container": "a".repeat(64),
                "image": IMAGE,
                "user": "10001:10001",
                "home": "/home/purlis",
                "device": "01JB0RUNNER0000000000000000",
                "key": "12".repeat(32),
                "paired": 1,
                "of": "first",
            })
        })
        .collect();
    let path = crate::machine::dir(config).join(crate::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::json!({
            "version": 1,
            "pools": [{ "name": "first", "kind": "docker", "image": IMAGE }],
            "runners": rows,
        })
        .to_string(),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// **A chat's runner is gone where its record names a runner of a pool this machine keeps, and
/// the runners kept here no longer list it** (#4528): what a launch reads where nothing was
/// listening as it went. A record that names no runner, a pool not kept, and a list that can't be
/// read or is empty say nothing.
#[test]
fn a_chat_whose_recorded_runner_is_kept_no_more_has_its_runner_gone() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    let chat = |pool: &str, runner: Option<&str>| crate::machine::ChatOnPool {
        pool: pool.to_owned(),
        workspace: "ide".to_owned(),
        runner: runner.map(str::to_owned),
        rest: Default::default(),
    };
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(plane, 1, chat("first", Some("first-old")));
        store.keep_chat_on_pool(plane, 2, chat("first", Some("first-new")));
        store.keep_chat_on_pool(plane, 3, chat("first", None));
        store.keep_chat_on_pool(plane, 4, chat("second", Some("second-old")));
    })
    .unwrap();
    let gone = |number| chat_s_runner_gone(config.path(), plane, number);
    assert!(!gone(1), "no list of runners says anything");

    keep_runners_named(config.path(), &["first-new"]);

    assert!(gone(1), "its runner is no longer kept");
    assert!(!gone(2), "its runner is kept");
    assert!(!gone(3), "its record names no runner");
    assert!(!gone(4), "its pool is not kept here");
    assert!(!gone(5), "no record of it");
}

/// Writes `<config>/runners-left.json` keeping each of `runners` as left behind on another engine,
/// as a removal that found Docker answering as another engine does (#2587, #6270).
fn leave_runners_behind(config: &std::path::Path, runners: &[&str]) {
    use std::os::unix::fs::PermissionsExt as _;
    const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let rows: Vec<serde_json::Value> = runners
        .iter()
        .map(|name| {
            serde_json::json!({
                "name": name,
                "pool": "first",
                "container": "b".repeat(64),
                "image": IMAGE,
                "user": "10001:10001",
                "home": "/home/purlis",
                "engine": "ABCD:EFGH",
                "since": 1,
            })
        })
        .collect();
    let path = crate::machine::dir(config).join(crate::runners::left::FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::json!({ "version": 1, "runners": rows }).to_string(),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// **A chat whose runner was left behind on another engine is not said to have lost its
/// runner** (#8473): a pool made again on the engine trusted now (#6270) forgets the old runner's
/// row, and keeps it in `runners-left.json`, its home there still. Its runner is left behind; one
/// in neither list is gone, as before.
#[test]
fn a_chat_whose_runner_was_left_behind_on_another_engine_is_not_said_gone() {
    use crate::runners::Whereabouts;

    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    let chat = |runner: &str| crate::machine::ChatOnPool {
        pool: "first".to_owned(),
        workspace: "ide".to_owned(),
        runner: Some(runner.to_owned()),
        rest: Default::default(),
    };
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(plane, 1, chat("first-old"));
        store.keep_chat_on_pool(plane, 2, chat("first-gone"));
        store.keep_chat_on_pool(plane, 3, chat("first-new"));
    })
    .unwrap();
    keep_runners_named(config.path(), &["first-new"]);
    leave_runners_behind(config.path(), &["first-old"]);

    let at = |number| where_chat_s_runner_is(config.path(), plane, number);
    assert_eq!(
        at(1),
        Some(Whereabouts::LeftBehind {
            home: "purlis-runner-first-old-home".to_owned(),
            container: "b".repeat(64),
        }),
        "its home is on the engine before, named"
    );
    assert!(
        !chat_s_runner_gone(config.path(), plane, 1),
        "a runner left behind is not gone"
    );
    // The guard: a runner in neither list is gone for good, as #4528 has it.
    assert_eq!(at(2), Some(Whereabouts::Gone));
    assert!(chat_s_runner_gone(config.path(), plane, 2));
    assert_eq!(at(3), Some(Whereabouts::Kept));
    assert_eq!(at(4), None, "no record of it");
}

/// **A pool added again under the name of a runner left behind on another engine makes its runner
/// under a name of its own** (#8473): one name is one runner, so a chat on the new runner, gone for
/// good later, is never read as left behind with the old one's home, nor one on the old one as gone.
#[test]
fn a_pool_added_under_a_name_left_behind_makes_its_runner_under_another_name() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    leave_runners_behind(config.path(), &["first"]);
    makes(&fake, DRAWN, IMAGE_OF_FIRST, &runner_answers());

    let kept = add_with(
        config.path(),
        &fake.docker(),
        &pool("first", Set::default()),
        &ours,
        &drawn,
    )
    .unwrap();

    assert_eq!(kept.name(), DRAWN, "not the name left behind");
    assert_eq!(kept.pool(), "first", "kept as the pool's runner");
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        DRAWN
    );
    // The new runner goes for good: gone, while the one left behind stays left behind.
    keep_runners_named(config.path(), &["second"]);
    let roster = runners::Roster::read(config.path()).unwrap();
    assert_eq!(roster.of(DRAWN), runners::Whereabouts::Gone);
    assert!(matches!(
        roster.of("first"),
        runners::Whereabouts::LeftBehind { .. }
    ));
}

/// **An update whose runner's name was left behind makes it under another name** (#8473): the
/// pool's runner made beside the old one after an update is named by its image, and that name
/// can be one a runner left behind on another engine has.
#[test]
fn an_update_whose_runners_name_was_left_behind_makes_it_under_another_name() {
    let config = tempfile::tempdir().unwrap();
    let ours = desktop();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &ours);
    let new_image = crate::dockerpool::Image::pinned(NEW).unwrap();
    leave_runners_behind(
        config.path(),
        &[&crate::dockerpool::successor_name("first", &new_image)],
    );
    makes(&fake, DRAWN, NEW, &successor_answers());

    let kept = follow_with(
        config.path(),
        &fake.docker(),
        "first",
        To::Same(crate::runnerimage::Kind::Runner, &new_image),
        &ours,
        &drawn,
        &says_nothing,
    )
    .unwrap()
    .expect("a runner made beside the old one");

    assert_eq!(kept.name(), DRAWN, "not the name left behind");
    assert_eq!(kept.of.as_deref(), Some("first"));
    assert_eq!(
        runners::runner_for(config.path(), "first").unwrap().name(),
        DRAWN
    );
}

/// The name a test draws for a runner whose own is taken.
const DRAWN: &str = "first-0badc0de";

/// Draws [`DRAWN`] for pool `first`.
fn drawn(pool: &str) -> Result<String, crate::dockerpool::Refused> {
    assert_eq!(pool, "first");
    Ok(DRAWN.to_owned())
}

/// **A runner's name is the pool's where no runner left behind has it** (#8473).
#[test]
fn a_new_runner_takes_the_name_it_wants_where_no_runner_left_behind_has_it() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(
        runners::name_for_a_new_runner(config.path(), "first", "first", &drawn).unwrap(),
        "first"
    );
    leave_runners_behind(config.path(), &["second"]);
    assert_eq!(
        runners::name_for_a_new_runner(config.path(), "first", "first", &drawn).unwrap(),
        "first"
    );
}

/// **A list of runners left behind that can't be read says nothing** (#8473): a runner missing
/// from `runners.json` may be in it, so it is not said gone.
#[test]
fn a_list_of_runners_left_behind_that_cannot_be_read_says_nothing_of_a_runner() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    crate::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            1,
            crate::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: Some("first-old".to_owned()),
                rest: Default::default(),
            },
        );
    })
    .unwrap();
    keep_runners_named(config.path(), &["first-new"]);
    let left = crate::machine::dir(config.path()).join(crate::runners::left::FILE);
    std::fs::write(&left, "not json").unwrap();

    assert_eq!(where_chat_s_runner_is(config.path(), plane, 1), None);
    assert!(!chat_s_runner_gone(config.path(), plane, 1));
}

// **A successor runner is seeded with its predecessor's code at the drain** (#9359, D13).

/// [`inspected_ours`], labelled with this desktop's device, as its container is made.
fn inspected_labelled() -> serde_json::Value {
    let mut inspect = inspected_ours();
    inspect[0]["Config"]["Labels"][crate::dockerpool::DEVICE_LABEL] =
        crate::dockerpool::device_tag(OURS).into();
    inspect
}

fn wanted() -> Vec<crate::codelink::Want> {
    vec![crate::codelink::Want {
        project: "01J9PRJCT00000000000000000".into(),
        repo: "workspaces/app/web".into(),
    }]
}

/// The seed container's `docker run`, or none.
fn the_seed(fake: &FakeDocker) -> Option<String> {
    fake.file("log")
        .lines()
        .find(|line| line.starts_with("run ") && line.contains(" seed-code /from /to "))
        .map(str::to_owned)
}

/// R-089: no network, the runner's confinement and user, a read-only root, the two homes alone,
/// the pool's memory and this desktop's device label.
#[test]
fn a_successor_is_seeded_by_a_confined_container_holding_the_two_homes_alone() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    let successor = a_pool_draining(config.path(), &fake);
    fake.set("inspect", &inspected_labelled().to_string());

    let said = seed_successor(config.path(), &fake.docker(), "first", &wanted()).unwrap();

    assert!(said.is_some());
    let tag = crate::dockerpool::device_tag(OURS);
    let seed = the_seed(&fake).expect("seeded");
    for part in [
        "run --rm --network none ".to_owned(),
        format!("--name purlis-runner-{successor}-{tag}-seed "),
        format!("--label purlis.device={tag} "),
        format!(
            "--label purlis.desktop={} ",
            runners::desktop_label(config.path())
        ),
        "--user 10001:10001 ".to_owned(),
        "--cap-drop ALL --security-opt no-new-privileges ".to_owned(),
        "--security-opt seccomp=".to_owned(),
        "--read-only ".to_owned(),
        "--env GIT_NO_LAZY_FETCH=1 ".to_owned(),
        "--memory 4096m --memory-swap 4096m ".to_owned(),
        format!("type=volume,source=purlis-runner-first-{tag}-home,target=/from,readonly "),
        format!("type=volume,source=purlis-runner-{successor}-{tag}-home,target=/to "),
    ] {
        assert!(seed.contains(&part), "{part}: {seed}");
    }
    assert_eq!(seed.matches("--mount ").count(), 2, "{seed}");
    assert!(
        seed.ends_with("seed-code /from /to 01J9PRJCT00000000000000000 workspaces/app/web"),
        "{seed}"
    );
}

/// What the fake was asked of pausing and seeding, in order.
fn paused_and_seeded(fake: &FakeDocker) -> Vec<String> {
    fake.file("log")
        .lines()
        .filter_map(|line| {
            if line.contains(" seed-code /from /to ") {
                Some("seed".to_owned())
            } else {
                (line.starts_with("pause ") || line.starts_with("unpause "))
                    .then(|| line.to_owned())
            }
        })
        .collect()
}

/// The predecessor is paused while its code is read, and unpaused however the seed ends, so the
/// drain can still ask it to forget this desktop.
#[test]
fn the_predecessor_is_paused_while_its_code_is_read_and_unpaused_however_the_seed_ends() {
    for fails in [false, true] {
        let config = tempfile::tempdir().unwrap();
        let fake = a_docker(&runner_answers());
        a_pool_draining(config.path(), &fake);
        fake.set("inspect", &inspected_labelled().to_string());
        if fails {
            fake.set("copy-fails", "1");
        }
        let kept = runners::named(config.path(), "first").unwrap().unwrap();
        let id = kept.made.container.as_str();

        let said = seed_successor(config.path(), &fake.docker(), "first", &wanted());

        assert_eq!(said.is_err(), fails, "{said:?}");
        assert_eq!(
            paused_and_seeded(&fake),
            [
                format!("pause {id}"),
                "seed".into(),
                format!("unpause {id}")
            ]
        );
    }
}

/// A predecessor that could not be paused is not read.
#[test]
fn a_predecessor_that_cannot_be_paused_is_not_seeded_from() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    fake.set("inspect", &inspected_labelled().to_string());
    fake.set("pause-fails", "1");

    let said = seed_successor(config.path(), &fake.docker(), "first", &wanted()).unwrap();

    assert_eq!(said, None);
    assert_eq!(the_seed(&fake), None, "{}", fake.file("log"));
    assert!(
        !fake.file("log").contains("\nunpause "),
        "{}",
        fake.file("log")
    );
}

/// R-088: a volume is read only through the predecessor's own container: one labelled as another
/// desktop's, or one whose container is gone, seeds nothing, whatever volume of its name is left.
#[test]
fn no_volume_is_read_but_the_one_the_predecessors_own_container_mounts() {
    let tag = crate::dockerpool::device_tag(OURS);
    let mut anothers = inspected_labelled();
    anothers[0]["Config"]["Labels"][crate::dockerpool::DEVICE_LABEL] = "0badcafe".into();
    for inspect in [anothers.to_string(), "[]".to_owned()] {
        let config = tempfile::tempdir().unwrap();
        let fake = a_docker(&runner_answers());
        a_pool_draining(config.path(), &fake);
        fake.set("inspect", &inspect);
        fake.set("volumes", &format!("purlis-runner-first-{tag}-home\n"));

        let said = seed_successor(config.path(), &fake.docker(), "first", &wanted());

        assert!(!matches!(said, Ok(Some(_))), "{said:?}");
        assert_eq!(the_seed(&fake), None, "{}", fake.file("log"));
    }
}

/// R-090: only branches cross, through git's checks, so the sandbox mark does not stop a seed.
#[test]
fn a_tainted_predecessors_code_is_seeded() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    fake.set("inspect", &inspected_labelled().to_string());
    let kept = runners::named(config.path(), "first").unwrap().unwrap();
    crate::runnertaint::mark(config.path(), &kept.made.container).unwrap();

    seed_successor(config.path(), &fake.docker(), "first", &wanted()).unwrap();

    assert!(the_seed(&fake).is_some(), "{}", fake.file("log"));
}

/// R-085: a seed that fails costs only speed: the drain goes on.
#[test]
fn a_seed_that_fails_never_holds_the_drain_back() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_draining(config.path(), &fake);
    fake.set("inspect", &inspected_labelled().to_string());
    fake.set("copy-fails", "1");

    assert!(seed_successor(config.path(), &fake.docker(), "first", &wanted()).is_err());
    let removed = drain(config.path(), &fake.docker(), "first", None).unwrap();

    assert!(removed.forgotten, "{removed:?}");
}

/// R-086: a project no folder of this desktop holds is not named to the seed, nor is the
/// project's own repository, a branch folder or a repository with no commit.
#[test]
fn a_seed_is_named_the_workspaces_repositories_of_projects_this_desktop_keeps() {
    let config = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    crate::machine::update(config.path(), |store| store.remember(project.path(), 1)).unwrap();
    let ours = crate::scaffold::planefile::id_to_hold_by(project.path()).unwrap();
    let held = |project: &str, path: &str, refs: usize| crate::codelink::held::Held {
        project: project.into(),
        path: path.into(),
        refs: (0..refs)
            .map(|_| crate::codelink::Ref {
                name: "refs/heads/main".into(),
                oid: "a".repeat(40),
            })
            .collect(),
        changed: Vec::new(),
    };

    let wanted = seeds_wanted(
        config.path(),
        &[
            held(&ours, "", 1),
            held(&ours, "workspaces/app/repos/web", 1),
            held(&ours, "workspaces/app/api", 1),
            held(&ours, "workspaces/app/empty", 0),
            held(&ours, "workspaces/app/.worktrees/web/fix", 1),
            held("01J9ANATHER000000000000000", "workspaces/app/repos/web", 1),
        ],
    )
    .unwrap();

    let want = |repo: &str| crate::codelink::Want {
        project: ours.clone(),
        repo: repo.into(),
    };
    assert_eq!(
        wanted,
        vec![want("workspaces/app/api"), want("workspaces/app/web")]
    );
}

/// **A carry cut short leaves nothing that holds the home** (#10753): its container is one of its
/// runner's leftovers.
#[test]
fn a_left_over_carry_container_is_found_and_removed() {
    let fake = a_docker(&runner_answers());
    let listed = format!("{} purlis-runner-gone-carry ours\n", "c".repeat(64));
    fake.set("containers", &listed);
    fake.set("containers-full", &listed);

    let removed = fake
        .docker()
        .remove_leftovers_of("gone", "ours", None, None)
        .unwrap();

    assert!(
        removed.contains(&"container purlis-runner-gone-carry".to_owned()),
        "{removed:?}"
    );
}

/// R-089: a seed container left going is one of its runner's leftovers.
#[test]
fn a_left_over_seed_container_is_found_and_removed() {
    let fake = a_docker(&runner_answers());
    let id = "c".repeat(64);
    fake.set(
        "containers",
        &format!("{id} purlis-runner-gone-seed ours\n"),
    );
    fake.set(
        "containers-full",
        &format!("{id} purlis-runner-gone-seed ours\n"),
    );

    let removed = fake
        .docker()
        .remove_leftovers_of("gone", "ours", None, None)
        .unwrap();

    assert!(
        removed.contains(&"container purlis-runner-gone-seed".to_owned()),
        "{removed:?}"
    );
}
