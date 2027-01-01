// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use purlis_session_protocol::hostlink::{LinkKey, Pinned};

use super::*;
use crate::dockerpool::{ContainerId, Made, Runner, User};
use crate::runners::{self, Set};

const OLD: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const NEW: &str = "ghcr.io/purlis/purlis-runner@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const TEAMS: &str = "registry.example/team/runner@sha256:1111111111111111111111111111111111111111111111111111111111111111";

fn image(named: &str) -> Image {
    Image::pinned(named).unwrap()
}

/// What [`Engine`]'s `docker` runs, `@AT@` being its folder.
const SCRIPT: &str = r#"#!/bin/sh
echo "$*" >> '@AT@/log'
for last in "$@"; do :; done
digest=${last##*@sha256:}
case "$1 $2" in
  'info --format') cat '@AT@/engine' ;;
  'system df') cat '@AT@/df' ;;
  'version --format') echo '[{"Name":"Engine"}]' ;;
  'pull '*) touch "@AT@/image-$digest" ;;
  'image inspect') [ -f "@AT@/image-$digest" ] || { echo 'No such image' >&2; exit 1; }
    echo '[{"Size":530000000,"Config":{"User":"10001:10001","Env":["HOME=/home/purlis"]}}]' ;;
  'image ls') [ -f '@AT@/ls-fails' ] && exit 1
    for one in '@AT@'/image-*; do echo "sha256:${one##*/image-}"; done ;;
  'container ls') [ -f '@AT@/hidden-use' ] || { [ -f "@AT@/used-$digest" ] && echo abc; }
    true ;;
  'image rm') [ -f '@AT@/rm-fails' ] && { echo 'the disk is gone' >&2; exit 1; }
    [ -f "@AT@/used-$digest" ] && { rm -f '@AT@/hidden-use'; echo 'conflict' >&2; exit 1; }
    rm "@AT@/image-$digest" ;;
  *) echo "not asked: $*" >&2; exit 9 ;;
esac
"#;

/// **A Docker engine that holds images**, each a file named by its digest: a pull adds one, `image
/// rm` takes it away, and refuses one that `used-<digest>` says a container uses, as Docker does.
/// `hidden-use` hides that use from `container ls` until then, as a container made between the two
/// is hidden.
struct Engine {
    dir: tempfile::TempDir,
}

impl Engine {
    fn called(id: &str) -> Engine {
        let dir = tempfile::tempdir().unwrap();
        let script = SCRIPT.replace("@AT@", &dir.path().display().to_string());
        stand_in::program(dir.path(), "docker", &script);
        let engine = Engine { dir };
        engine.set("engine", id);
        engine
    }

    fn docker(&self) -> Docker {
        Docker::at(self.dir.path().join("docker"))
            .with_settings_in(self.dir.path().join("settings"))
    }

    /// This engine's `docker`, its pulls recorded in `config`.
    fn recording(&self, config: &Path) -> Docker {
        self.docker().recording_pulls_in(config)
    }

    fn set(&self, name: &str, text: &str) {
        std::fs::write(self.dir.path().join(name), text).unwrap();
    }

    fn unset(&self, name: &str) {
        std::fs::remove_file(self.dir.path().join(name)).unwrap();
    }

    /// `named` is on the engine, and nobody here pulled it.
    fn holds(&self, named: &str) {
        self.set(&format!("image-{}", image(named).digest()), "");
    }

    fn has(&self, named: &str) -> bool {
        self.dir
            .path()
            .join(format!("image-{}", image(named).digest()))
            .exists()
    }

    fn uses(&self, named: &str) {
        self.set(&format!("used-{}", image(named).digest()), "");
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("log")).unwrap_or_default()
    }
}

fn made(name: &str, named: &str, id: char) -> Made {
    Made {
        container: ContainerId::new(&id.to_string().repeat(64)).unwrap(),
        runner: Runner::new(
            name,
            image(named),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    }
}

fn pinned(device: &str) -> Pinned {
    Pinned {
        device: device.into(),
        key: LinkKey::generate().unwrap().public(),
    }
}

/// Pool `first` of `named`, with a runner of it that `engine` made.
fn a_pool(config: &Path, named: &str, engine: Option<&str>) {
    let pool = runners::Pool::new("first", image(named), Set::default()).unwrap();
    runners::record_pool(config, &pool).unwrap();
    let locked = runners::lock(config);
    runners::keep_for_its_pool(
        config,
        "first",
        &made("first", named, 'a'),
        &pinned("01JB0RUNNER0000000000000000"),
        &pinned("01JA0DESKT0P00000000000000"),
        &locked,
    )
    .unwrap();
    made_by(config, "first", engine, &locked);
}

/// The pool moves to `named`, and its older runner drains.
fn moved_to(config: &Path, named: &str, engine: Option<&str>) {
    let locked = runners::lock(config);
    runners::succeed_locked(
        config,
        "first",
        &made("first-next", named, 'b'),
        &pinned("01JB0RUNNER0000000000000001"),
        &pinned("01JA0DESKT0P00000000000000"),
        &locked,
    )
    .unwrap();
    made_by(config, "first-next", engine, &locked);
}

fn made_by(config: &Path, name: &str, engine: Option<&str>, locked: &runners::Locked) {
    let engine = engine.map(str::to_owned);
    runners::note_locked(config, name, |kept| kept.engine = engine, locked).unwrap();
}

/// The older runner is gone, as a drain leaves it.
fn drained(config: &Path) {
    let old = runners::named(config, "first").unwrap().unwrap();
    note_ran(config, &old);
    runners::forget(config, "first").unwrap();
}

/// Every image recorded was pulled long enough ago to go unused.
fn pulled_long_ago(config: &Path) {
    let mut held = load(config).unwrap().unwrap();
    for one in &mut held.images {
        one.pulled = 1;
    }
    write(config, &held).unwrap();
}

fn removed(swept: &Swept) -> Vec<&str> {
    swept.removed.iter().map(|(one, _)| one.as_str()).collect()
}

fn recorded(config: &Path) -> Vec<String> {
    read(config)
        .unwrap()
        .iter()
        .map(|one| one.image.as_str().to_owned())
        .collect()
}

/// **After an update the old image goes and the new one stays** (#10755): only once the older
/// runner of it is removed, by its digest, never by force, and nothing else is pruned.
#[test]
fn the_old_image_goes_once_the_older_runner_is_removed_and_the_new_one_stays() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    docker.declared(&image(OLD)).unwrap();
    a_pool(config, OLD, Some("engine-a"));
    docker.declared(&image(NEW)).unwrap();
    moved_to(config, NEW, Some("engine-a"));

    assert_eq!(remove_unused(config, &docker).unwrap(), Swept::default());
    assert!(engine.has(OLD), "its older runner still runs on it");

    drained(config);
    let swept = remove_unused(config, &docker).unwrap();
    assert_eq!(removed(&swept), [OLD]);
    assert_eq!(swept.removed[0].1, Some(530_000_000), "how much is said");
    assert!(!engine.has(OLD) && engine.has(NEW));
    assert_eq!(recorded(config), [NEW]);
    let log = engine.log();
    assert!(log.contains(&format!("image rm {OLD}")), "{log}");
    assert!(!log.contains("--force") && !log.contains("prune"), "{log}");
}

#[test]
fn an_image_that_was_there_before_the_desktop_asked_for_it_is_left_alone() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    engine.holds(OLD);
    docker.declared(&image(OLD)).unwrap();
    a_pool(config, OLD, Some("engine-a"));
    moved_to(config, NEW, Some("engine-a"));
    drained(config);
    assert_eq!(remove_unused(config, &docker).unwrap(), Swept::default());
    assert!(engine.has(OLD));
    assert!(!engine.log().contains("image rm"), "{}", engine.log());
}

/// A container purlis knows nothing of uses it: it stays, with nothing said, whether it is found
/// before the removal or Docker refuses the removal for it.
#[test]
fn an_image_another_container_uses_stays_and_is_no_failure() {
    for hidden in [false, true] {
        let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
        let (config, docker) = (config.path(), engine.recording(config.path()));
        docker.declared(&image(OLD)).unwrap();
        a_pool(config, OLD, Some("engine-a"));
        moved_to(config, NEW, Some("engine-a"));
        drained(config);
        engine.uses(OLD);
        if hidden {
            engine.set("hidden-use", "");
        }
        assert_eq!(remove_unused(config, &docker).unwrap(), Swept::default());
        assert!(engine.has(OLD));
        assert_eq!(engine.log().contains("image rm"), hidden);
        assert_eq!(recorded(config), [OLD], "it goes once that container has");
    }
}

#[test]
fn a_removal_that_fails_is_said_and_tried_again_at_the_next_look() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    docker.declared(&image(OLD)).unwrap();
    a_pool(config, OLD, Some("engine-a"));
    moved_to(config, NEW, Some("engine-a"));
    drained(config);
    engine.set("rm-fails", "");
    let swept = remove_unused(config, &docker).unwrap();
    assert!(swept.removed.is_empty());
    let said = swept.said();
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("the disk is gone"), "{said:?}");
    engine.unset("rm-fails");
    assert_eq!(removed(&remove_unused(config, &docker).unwrap()), [OLD]);
}

/// **One engine's image says nothing of another's**: the record names its engine, and a `docker`
/// that reaches another removes nothing.
#[test]
fn an_image_is_removed_only_on_the_engine_it_was_pulled_on() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let (here, there) = (Engine::called("engine-a"), Engine::called("engine-b"));
    there.recording(config).declared(&image(OLD)).unwrap();
    here.holds(OLD);
    a_pool(config, OLD, Some("engine-b"));
    moved_to(config, NEW, Some("engine-b"));
    drained(config);
    assert_eq!(
        remove_unused(config, &here.docker()).unwrap(),
        Swept::default()
    );
    assert!(here.has(OLD));
    assert_eq!(unused_engines(config).unwrap(), ["engine-b"]);
    assert_eq!(
        pool_on(config, "engine-b").unwrap().as_deref(),
        Some("first"),
        "the pool that reaches it"
    );
    assert_eq!(
        removed(&remove_unused(config, &there.docker()).unwrap()),
        [OLD]
    );
    assert!(here.has(OLD) && !there.has(OLD));
}

#[test]
fn an_image_in_use_on_one_engine_goes_from_another() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let (here, there) = (Engine::called("engine-a"), Engine::called("engine-b"));
    here.recording(config).declared(&image(OLD)).unwrap();
    there.recording(config).declared(&image(OLD)).unwrap();
    a_pool(config, OLD, Some("engine-a"));
    pulled_long_ago(config);
    assert_eq!(unused_engines(config).unwrap(), ["engine-b"]);
}

/// A runner kept before its engine was says nothing of where it is, so its image is in use on any.
#[test]
fn a_runner_whose_engine_is_not_known_keeps_its_image_everywhere() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let config = config.path();
    engine.recording(config).declared(&image(OLD)).unwrap();
    a_pool(config, OLD, None);
    pulled_long_ago(config);
    assert!(unused_engines(config).unwrap().is_empty());
}

/// **An image Pool setup downloads before its pool is made is not taken from under it**: one no
/// runner ran goes only a day after its download.
#[test]
fn an_image_no_runner_ran_yet_is_kept_for_a_day() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let config = config.path();
    engine.recording(config).declared(&image(NEW)).unwrap();
    assert!(unused_engines(config).unwrap().is_empty());
    pulled_long_ago(config);
    assert_eq!(unused_engines(config).unwrap(), ["engine-a"]);
}

/// **Images from before this shipped are recorded once, where a kept runner names their digest**:
/// purlis's own alone, since nothing says who pulled a team's.
#[test]
fn an_image_from_before_the_record_is_recorded_only_where_a_kept_runner_names_it() {
    for (named, taken) in [(OLD, vec![OLD.to_owned()]), (TEAMS, Vec::new())] {
        let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
        let config = config.path();
        engine.holds(named);
        a_pool(config, named, Some("engine-a"));
        begin(config);
        assert_eq!(recorded(config), taken);
        moved_to(config, NEW, Some("engine-a"));
        begin(config);
        assert_eq!(recorded(config), taken, "once, not at every look");
        drained(config);
        remove_unused(config, &engine.docker()).unwrap();
        assert_eq!(engine.has(named), taken.is_empty());
    }
}

#[test]
fn an_image_already_gone_is_forgotten_and_one_that_cannot_be_read_is_kept() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    docker.declared(&image(OLD)).unwrap();
    pulled_long_ago(config);
    engine.unset(&format!("image-{}", image(OLD).digest()));
    engine.set("ls-fails", "");
    assert_eq!(remove_unused(config, &docker).unwrap().failed.len(), 1);
    assert_eq!(recorded(config), [OLD]);
    engine.unset("ls-fails");
    assert_eq!(remove_unused(config, &docker).unwrap(), Swept::default());
    assert!(recorded(config).is_empty());
}

/// Nothing is removed on a record that cannot be read, this one or the runners', and it is not
/// written over.
#[test]
fn a_record_that_cannot_be_read_removes_nothing_and_is_never_written_over() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    docker.declared(&image(OLD)).unwrap();
    pulled_long_ago(config);
    let folder = purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config)).unwrap();
    folder
        .replace_file(crate::machine::RUNNERS_FILE, b"not json")
        .unwrap();
    assert!(remove_unused(config, &docker).is_err());
    std::fs::remove_file(crate::machine::dir(config).join(crate::machine::RUNNERS_FILE)).unwrap();
    for text in ["not json", r#"{"version": 2, "images": []}"#] {
        folder.replace_file(FILE, text.as_bytes()).unwrap();
        assert!(remove_unused(config, &docker).is_err());
        docker.declared(&image(NEW)).unwrap();
        engine.unset(&format!("image-{}", image(NEW).digest()));
        let path = crate::machine::dir(config).join(FILE);
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    }
    assert!(engine.has(OLD));
}

/// What a newer build added stays on the entry it was on (#10696).
#[test]
fn a_rewrite_keeps_what_a_newer_build_wrote() {
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    docker.declared(&image(OLD)).unwrap();
    let path = crate::machine::dir(config).join(FILE);
    let now = || -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    };
    let newer = crate::unknownkeys::as_a_newer_build_writes(&now(), &[]);
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .unwrap()
        .replace_file(FILE, newer.to_string().as_bytes())
        .unwrap();
    docker.declared(&image(NEW)).unwrap();
    let after = now();
    assert_eq!(after["later"], newer["later"]);
    assert_eq!(after["images"][0], newer["images"][0]);
    assert_eq!(after["images"].as_array().unwrap().len(), 2);
}

/// What `docker system df --verbose` prints for `volumes`, each a name and its size.
fn volumes_table(volumes: &[(&str, &str)]) -> String {
    let mut table = "Images space usage:\n\nREPOSITORY   TAG   IMAGE ID   CREATED   SIZE\n\n\
                     Local Volumes space usage:\n\nVOLUME NAME   LINKS   SIZE\n"
        .to_owned();
    for (name, size) in volumes {
        table.push_str(&format!("{name}   1   {size}\n"));
    }
    table
}

/// **What a pool's engine says of its disk** (#10756): the older runners' homes and the runner
/// images purlis knows of, never the current runner's home, which its own host measures.
#[test]
fn an_engine_says_what_a_pools_older_runners_and_the_runner_images_hold() {
    use crate::pooldisk::{EnginesPart, engines_part};
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    docker.declared(&image(OLD)).unwrap();
    a_pool(config, OLD, Some("engine-a"));
    docker.declared(&image(NEW)).unwrap();
    engine.set(
        "df",
        &volumes_table(&[("purlis-runner-first-home", "120GB")]),
    );
    assert_eq!(
        engines_part(config, &docker, "first"),
        EnginesPart::Read {
            older: Some(0),
            images: Some(1_060_000_000)
        },
        "it has no older runner, and its own home is not one"
    );

    moved_to(config, NEW, Some("engine-a"));
    engine.set(
        "df",
        &volumes_table(&[
            ("purlis-runner-first-home", "120GB"),
            ("purlis-runner-first-next-home", "3GB"),
            ("somebody-elses", "400GB"),
        ]),
    );
    assert_eq!(
        engines_part(config, &docker, "first"),
        EnginesPart::Read {
            older: Some(120_000_000_000),
            images: Some(1_060_000_000)
        }
    );
}

/// **A size the engine did not say is not read**, and is never counted as nothing.
#[test]
fn an_older_runners_home_or_an_image_with_no_size_is_not_read() {
    use crate::pooldisk::{EnginesPart, engines_part};
    let (config, engine) = (tempfile::tempdir().unwrap(), Engine::called("engine-a"));
    let (config, docker) = (config.path(), engine.recording(config.path()));
    docker.declared(&image(OLD)).unwrap();
    a_pool(config, OLD, Some("engine-a"));
    docker.declared(&image(NEW)).unwrap();
    moved_to(config, NEW, Some("engine-a"));
    let older = |table: &str| {
        engine.set("df", table);
        match engines_part(config, &docker, "first") {
            EnginesPart::Read { older, images } => {
                assert_eq!(images, Some(1_060_000_000));
                older
            }
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        older(&volumes_table(&[("purlis-runner-first-home", "N/A")])),
        None
    );
    assert_eq!(older(&volumes_table(&[("somebody-elses", "1GB")])), None);
    assert_eq!(older("no table at all\n"), None);

    engine.unset(&format!("image-{}", image(OLD).digest()));
    engine.set("ls-fails", "");
    engine.set("df", &volumes_table(&[("purlis-runner-first-home", "2GB")]));
    assert_eq!(
        engines_part(config, &docker, "first"),
        EnginesPart::Read {
            older: Some(2_000_000_000),
            images: None
        }
    );
}

/// **Two pools on one engine are on one disk**, which this machine's own records say: no engine is
/// asked, so one that does not answer changes nothing of it.
#[test]
fn a_pools_disk_is_its_engines_as_this_machine_keeps_it() {
    use crate::pooldisk::disk_of;
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    assert_eq!(disk_of(config, "first"), "pool:first");
    a_pool(config, OLD, Some("engine-a"));
    assert_eq!(disk_of(config, "first"), "engine:engine-a");
    assert_eq!(disk_of(config, "second"), "pool:second");
}
