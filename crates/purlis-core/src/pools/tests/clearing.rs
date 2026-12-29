// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! When a stopped runner's home is cleared for it (#10754): once a stop, and again only for what
//! the last clearing had to leave.

use super::*;
use crate::dockerpool::clearing::HomeCleared;
use crate::dockerpool::clearing::tests::Engine;
use crate::pools::clearing::{FILE, HomeLook, clear_stopped_home};

/// `first`, draining and stopped at `stopped`, on an engine that gives a clearing its name.
fn a_stopped_runner(config: &Path, stopped: u64) -> Engine {
    let fake = a_docker(&runner_answers());
    a_stopped_runner_draining(config, &fake, 0);
    let engine = Engine::over(fake);
    stopped_at(&engine, stopped);
    engine
}

fn stopped_at(engine: &Engine, at: u64) {
    let mut inspect = inspected_ours();
    inspect[0]["State"]["Running"] = false.into();
    let at = jiff::Timestamp::from_second(i64::try_from(at).unwrap()).unwrap();
    inspect[0]["State"]["FinishedAt"] = at.to_string().into();
    engine.fake.set("inspect", &inspect.to_string());
}

fn look(config: &Path, engine: &Engine) -> HomeLook {
    clear_stopped_home(config, &engine.docker(), "first").unwrap()
}

fn cleared(bytes: u64, more: bool, again: Option<u64>) -> HomeLook {
    HomeLook::Cleared(HomeCleared { bytes, more, again })
}

/// The last clearing's record, as if it had been `hours` earlier.
fn earlier(config: &Path, hours: u64) {
    let path = crate::machine::dir(config).join(FILE);
    let mut record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let at = record["runners"][0]["looked"].as_u64().unwrap();
    record["runners"][0]["looked"] = (at - hours * 3600).into();
    std::fs::write(&path, record.to_string()).unwrap();
}

/// What `df` prints of a disk of 400 GB with `free` GB free.
fn disk(free: u64) -> String {
    let blocks = |gb: u64| gb * 1_000_000_000 / 1024;
    format!(
        "Filesystem 1024-blocks Used Available Capacity Mounted on\noverlay {} 0 {} 0% /\n",
        blocks(400),
        blocks(free)
    )
}

#[test]
fn a_stopped_home_is_cleared_once_until_its_runner_has_run_since() {
    let config = tempfile::tempdir().unwrap();
    let stop = runners::now() - 24 * 3600;
    let engine = a_stopped_runner(config.path(), stop);

    assert_eq!(look(config.path(), &engine), cleared(4096, false, None));
    assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs);
    assert_eq!(engine.calls(), ["create clearing", "start clearing"]);

    // It ran for a while and stopped again.
    stopped_at(&engine, stop + 3600);
    assert_eq!(look(config.path(), &engine), cleared(4096, false, None));
    assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs);
}

/// **A pool's own runner that suspended itself is cleared as a draining one is**, and one that
/// runs is not: its host does it.
#[test]
fn a_pools_own_runner_is_cleared_while_it_is_stopped() {
    let config = tempfile::tempdir().unwrap();
    let fake = a_docker(&runner_answers());
    a_pool_added(config.path(), &fake, &desktop());
    fake.set("containers", &format!("{ID}\n"));
    let engine = Engine::over(fake);
    assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs);
    assert!(engine.calls().iter().all(|call| !call.contains("clearing")));

    stopped_at(&engine, runners::now() - 60);
    assert_eq!(look(config.path(), &engine), cleared(4096, false, None));
}

/// **Outputs used within the hour before the stop go once it is over**, by one more clearing. One
/// that says a time the stop cannot explain is not asked again.
#[test]
fn outputs_used_too_lately_are_cleared_once_their_hour_is_over() {
    let now = runners::now();
    for (stopped, again, comes_back) in [
        (now - 1800, now + 1800, false),
        (now - 2 * 3600, now - 3600, true),
        (now - 24 * 3600, now - 60, false),
    ] {
        let config = tempfile::tempdir().unwrap();
        let engine = a_stopped_runner(config.path(), stopped);
        engine.at("says", &format!("build-outputs v1 0 done {again}\n"));
        assert_eq!(look(config.path(), &engine), cleared(0, false, Some(again)));
        engine.at("says", "build-outputs v1 7 done -\n");
        let then = look(config.path(), &engine);
        if comes_back {
            assert_eq!(then, cleared(7, false, None));
        } else {
            assert_eq!(then, HomeLook::LeftAsItIs, "{stopped} {again}");
        }
        assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs);
    }
}

/// **What only a low disk clears is cleared when the engine's disk is low**, an hour after the last
/// clearing at the soonest, and the disk is asked after only where something is left for it.
#[test]
fn a_low_disk_clears_a_stopped_home_again_where_more_was_left() {
    let config = tempfile::tempdir().unwrap();
    let engine = a_stopped_runner(config.path(), runners::now() - 24 * 3600);
    engine.at("says", "build-outputs v1 0 more -\n");
    engine.fake.set("free", &disk(300));
    assert_eq!(look(config.path(), &engine), cleared(0, true, None));

    earlier(config.path(), 2);
    assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs, "room");
    let asked = || engine.fake.file("log").matches("--entrypoint df").count();
    let once = asked();
    engine.fake.set("free", &disk(3));
    assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs);
    assert_eq!(asked(), once, "the disk is asked after once an hour");
    earlier(config.path(), 2);
    assert_eq!(look(config.path(), &engine), cleared(0, true, None));
    assert_eq!(
        look(config.path(), &engine),
        HomeLook::LeftAsItIs,
        "not within the hour"
    );

    engine.at("says", "build-outputs v1 9 done -\n");
    earlier(config.path(), 2);
    assert_eq!(look(config.path(), &engine), cleared(9, false, None));
    earlier(config.path(), 2);
    std::fs::write(engine.fake.file_path("log"), "").unwrap();
    assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs);
    assert!(!engine.fake.file("log").contains("--entrypoint df"));
}

/// **No image or no engine leaves the runner as it is and says why**, and the next look waits.
#[test]
fn a_home_that_could_not_be_cleared_says_why_and_waits() {
    let config = tempfile::tempdir().unwrap();
    let engine = a_stopped_runner(config.path(), runners::now() - 3600);
    engine.at("create-fails", "Error: No such image");
    let why = clear_stopped_home(config.path(), &engine.docker(), "first").unwrap_err();
    assert!(why.to_string().contains("No such image"), "{why}");
    let calls = engine.calls().len();
    assert_eq!(look(config.path(), &engine), HomeLook::LeftAsItIs);
    assert_eq!(engine.calls().len(), calls, "not tried again at once");
    assert!(!crate::machine::dir(config.path()).join(FILE).exists());

    let config = tempfile::tempdir().unwrap();
    let _made = a_stopped_runner(config.path(), runners::now() - 3600);
    let no_engine = crate::dockerpool::Docker::at(config.path().join("no-docker"))
        .with_settings_in(config.path().join("settings"));
    assert!(clear_stopped_home(config.path(), &no_engine, "first").is_err());
}

/// **A clearing cut short is not noted as done**, so another settles it.
#[test]
fn a_clearing_cut_short_is_not_taken_for_one_that_ended() {
    let config = tempfile::tempdir().unwrap();
    let engine = a_stopped_runner(config.path(), runners::now() - 3600);
    engine.at("clear-exit", "137");
    assert!(clear_stopped_home(config.path(), &engine.docker(), "first").is_err());
    assert!(!crate::machine::dir(config.path()).join(FILE).exists());
}

/// **A home the pool's image would not find where it is stays as it is.**
#[test]
fn a_home_at_another_place_than_the_images_is_left_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    let engine = a_stopped_runner(config.path(), runners::now() - 3600);
    let to = runners::runner_for(config.path(), "first").unwrap();
    let moved = crate::dockerpool::Runner::new(
        to.name(),
        to.made.runner.image().clone(),
        to.made.runner.user(),
        "/home/another",
    )
    .unwrap()
    .of_desktop(OURS);
    let locked = runners::lock(config.path());
    runners::note_locked(
        config.path(),
        to.name(),
        |row| row.made.runner = moved.clone(),
        &locked,
    )
    .unwrap();
    drop(locked);
    let why = clear_stopped_home(config.path(), &engine.docker(), "first").unwrap_err();
    assert!(why.to_string().contains("another home or user"), "{why}");
    assert!(engine.calls().is_empty(), "{:?}", engine.calls());
}

/// **A record that cannot be read clears nothing, and is left as it is.**
#[test]
fn a_record_of_clearings_that_cannot_be_read_clears_nothing() {
    let config = tempfile::tempdir().unwrap();
    let engine = a_stopped_runner(config.path(), runners::now() - 3600);
    assert_eq!(look(config.path(), &engine), cleared(4096, false, None));
    let path = crate::machine::dir(config.path()).join(FILE);
    std::fs::write(&path, r#"{"version": 2, "runners": []}"#).unwrap();
    let calls = engine.calls().len();
    assert!(clear_stopped_home(config.path(), &engine.docker(), "first").is_err());
    assert_eq!(engine.calls().len(), calls);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"version": 2, "runners": []}"#
    );
}

/// **What a newer purlis wrote beside a clearing stays**, and a runner kept no more is forgotten.
#[test]
fn the_record_keeps_what_it_does_not_know_and_only_the_runners_kept() {
    let config = tempfile::tempdir().unwrap();
    let engine = a_stopped_runner(config.path(), runners::now() - 3600);
    look(config.path(), &engine);
    let path = crate::machine::dir(config.path()).join(FILE);
    let read = || -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    };
    let mut record = read();
    record["later"] = "kept".into();
    let mut gone = record["runners"][0].clone();
    gone["container"] = "0".repeat(64).into();
    record["runners"].as_array_mut().unwrap().push(gone);
    std::fs::write(&path, record.to_string()).unwrap();
    stopped_at(&engine, runners::now() - 60);
    look(config.path(), &engine);
    let record = read();
    assert_eq!(record["later"], "kept");
    assert_eq!(record["runners"].as_array().unwrap().len(), 1, "{record}");
    assert_eq!(record["runners"][0]["container"], ID);
}

/// **A runner removed while its home was cleared is swept under the runners' lock**: a pool being
/// added again under its name holds that, and its new container must not be taken for a leftover.
#[test]
fn a_runner_removed_during_its_clearing_is_swept_only_once_no_pool_is_being_added() {
    let config = tempfile::tempdir().unwrap();
    let engine = a_stopped_runner(config.path(), runners::now() - 3600);
    let kept = first_kept(config.path());
    let locked = runners::lock(config.path());
    runners::forget_locked(config.path(), "first", &locked).unwrap();
    std::thread::scope(|scope| {
        let sweeps = scope.spawn(|| {
            crate::pools::clearing::swept_if_removed(config.path(), &engine.docker(), &kept)
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        let log = engine.fake.file("log");
        assert!(!log.contains("--filter name="), "{log}");
        drop(locked);
        assert!(sweeps.join().unwrap().unwrap());
    });
    assert!(engine.fake.file("log").contains("--filter name="));
}
