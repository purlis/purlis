// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::dockerpool::{ContainerId, Image, Made, Runner, User};
use crate::runners::Set;

fn bound(pool: &str, definition: &str, image: &str) -> Bound {
    Bound {
        pool: pool.into(),
        definition: definition.into(),
        image: image.into(),
        runner: "01JB0RUNNER0000000000000000".into(),
        runner_key: "ab".repeat(32),
        runner_image: image.into(),
        pod: String::new(),
        engine: "this machine's Docker (/var/run/docker.sock)".into(),
        marked: false,
    }
}

#[test]
fn nobody_is_opted_in_until_the_person_says() {
    let opt_ins = OptIns::default();
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked
    );
}

#[test]
fn an_opt_in_holds_for_its_personas_login_on_its_pool_as_it_was() {
    let opt_ins = OptIns::default();
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));

    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Allowed
    );
    assert_eq!(
        opt_ins.standing("steward", "id-bank", &bound("builds", "d1", "i1")),
        Standing::Unasked,
        "another login of the persona is asked apart"
    );
    assert_eq!(
        opt_ins.standing("reviewer", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked,
        "another persona is asked apart"
    );
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("tests", "d1", "i1")),
        Standing::Unasked,
        "another pool is asked apart"
    );
}

#[test]
fn a_changed_image_definition_or_runner_asks_again() {
    let opt_ins = OptIns::default();
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));
    let paired_again = Bound {
        runner: "01JB0OTHER00000000000000000".into(),
        runner_key: "cd".repeat(32),
        ..bound("builds", "d1", "i1")
    };

    for now in [
        bound("builds", "d1", "i2"),
        bound("builds", "d2", "i1"),
        paired_again,
    ] {
        assert_eq!(
            opt_ins.standing("steward", "id-shop", &now),
            Standing::Changed,
            "{now:?}"
        );
    }
}

#[test]
fn a_pools_answers_are_forgotten_with_its_mark() {
    let opt_ins = OptIns::default();
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));
    opt_ins.allow("steward", "id-shop", "shop", bound("tests", "d1", "i1"));
    opt_ins.forget_pool("builds").unwrap();
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked
    );
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("tests", "d1", "i1")),
        Standing::Allowed
    );
}

#[test]
fn kept_off_stands_until_the_pool_changes() {
    let opt_ins = OptIns::default();
    opt_ins
        .keep_off("steward", "id-shop", "shop", bound("builds", "d1", "i1"))
        .unwrap();

    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::KeptOff
    );
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i2")),
        Standing::Changed
    );
}

#[test]
fn a_runner_is_shown_to_be_yours_only_on_this_machines_docker() {
    let named = owned(Ok("/var/run/docker.sock".into())).unwrap();
    let refused = owned(Err(
        "this machine's DOCKER_HOST is tcp://build-box.example:2376, an engine purlis cannot \
         tell is on this machine"
            .into(),
    ))
    .unwrap_err();

    assert_eq!(named, "this machine's Docker");
    assert!(
        refused.contains("tcp://build-box.example:2376"),
        "{refused}"
    );
    assert!(refused.contains("sends no vault value there"), "{refused}");
}

fn image(hex: char) -> Image {
    Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        hex.to_string().repeat(64)
    ))
    .unwrap()
}

fn kept(device: &str, key: u8, of: Image) -> Kept {
    Kept {
        made: Made {
            container: ContainerId::new(&"e".repeat(64)).unwrap(),
            runner: Runner::new(
                "builds",
                of,
                User::new(10001, 10001).unwrap(),
                "/home/purlis",
            )
            .unwrap(),
        },
        pinned: purlis_session_protocol::hostlink::Pinned {
            device: device.into(),
            key: purlis_session_protocol::hostlink::PublicKey::from_bytes([key; 32]),
        },
        paired: 0,
        of: None,
        draining: false,
        carried: false,
        carry_failed: false,
        unpaired: false,
        signed_out: Vec::new(),
        sign_in_again: Vec::new(),
        last_stop: None,
        held: false,
        engine: None,
        home_created: None,
    }
}

#[test]
fn a_pools_bound_follows_its_image_its_limits_and_its_runner() {
    let one = Pool::new("builds", image('a'), Set::default()).unwrap();
    let moved = Pool::new("builds", image('b'), Set::default()).unwrap();
    let limited = Pool::new(
        "builds",
        image('a'),
        Set {
            memory_mib: Some(8192),
            ..Set::default()
        },
    )
    .unwrap();
    let runner = kept("01JB0RUNNER0000000000000000", 1, image('a'));
    let again = kept("01JB0OTHER00000000000000000", 2, image('a'));
    let engine = "this machine's Docker (/var/run/docker.sock)";

    let a = Bound::of(&one, &runner, engine);
    assert_eq!(
        a,
        Bound::of(&one, &runner, engine),
        "the same pool, the same bound"
    );
    assert_eq!(a.image, "a".repeat(64));
    assert_eq!(a.runner_key, "01".repeat(32));
    assert_ne!(a.definition, Bound::of(&moved, &runner, engine).definition);
    assert_ne!(
        a.definition,
        Bound::of(&limited, &runner, engine).definition
    );
    assert_ne!(a, Bound::of(&one, &again, engine), "a runner paired again");
}

/// A pool `first` that moved on to a new runner, its runner before kept draining (#2749).
fn a_pool_with_a_runner_draining() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    let path = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    let row = |name: &str, device: &str, extra: serde_json::Value| {
        let mut row = serde_json::json!({
            "name": name,
            "pool": "docker",
            "container": "e".repeat(64),
            "image": image,
            "user": "10001:10001",
            "home": "/home/purlis",
            "device": device,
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
        "pools": [{ "name": "first", "kind": "docker", "image": image }],
        "runners": [
            row("first", "01JB0DRAINING000000000000000", serde_json::json!({ "draining": true })),
            row("first-01234567", "01JB0NEW00000000000000000000", serde_json::json!({ "of": "first" })),
        ],
    });
    std::fs::write(&path, text.to_string()).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    config
}

/// A chat that stays on a draining runner is reached over a link its host says reached
/// `<pool>/<runner>` (#3417): it is judged by its pool and that runner as they are kept, by the
/// same check as any runner chat, never by the pool's runner now.
#[test]
fn a_chat_on_a_link_relayed_before_its_pool_moved_on_is_judged_by_the_runner_it_reached() {
    let config = a_pool_with_a_runner_draining();
    let here = || Ok("/var/run/docker.sock".into());

    let draining =
        Bound::over_the_link_with(here(), config.path(), "first", Some("first/first")).unwrap();
    let new =
        Bound::over_the_link_with(here(), config.path(), "first", Some("first/first-01234567"))
            .unwrap();

    assert_eq!(draining.pool, "first", "its pool, by its own name");
    assert_eq!(draining.runner, "01JB0DRAINING000000000000000");
    assert_eq!(new.runner, "01JB0NEW00000000000000000000");
    assert_eq!(draining.definition, new.definition, "the one pool");
}

/// **A link named as its host names it now, `<pool>/<runner>@<key>`** (#8734): it is judged by
/// the runner kept under that name with that key, the key its link was pinned to, and one that
/// names another key than the one kept is refused.
#[test]
fn a_chat_on_a_link_named_with_its_runners_key_is_judged_by_the_runner_kept_with_that_key() {
    let config = a_pool_with_a_runner_draining();
    let here = || Ok("/var/run/docker.sock".into());
    let pinned = "12".repeat(32);

    let draining = Bound::over_the_link_with(
        here(),
        config.path(),
        "first",
        Some(&format!("first/first@{pinned}")),
    )
    .unwrap();
    let new = Bound::over_the_link_with(
        here(),
        config.path(),
        "first",
        Some(&format!("first/first-01234567@{pinned}")),
    )
    .unwrap();
    assert_eq!(draining.runner, "01JB0DRAINING000000000000000");
    assert_eq!(new.runner, "01JB0NEW00000000000000000000");

    for reached in [
        format!("first/first@{}", "ee".repeat(32)),
        format!("first/first-01234567@{}", "ee".repeat(32)),
        "first/first@".to_owned(),
    ] {
        assert!(
            Bound::over_the_link_with(here(), config.path(), "first", Some(&reached)).is_err(),
            "{reached}"
        );
    }
}

/// **A chat that ran without the sandbox on a Docker pool's runner bars tools and tokens there**,
/// as it bars browser logins, whichever runner of the pool the link reached.
#[test]
fn a_docker_runner_a_chat_ran_on_without_the_sandbox_is_sent_nothing() {
    let config = a_pool_with_a_runner_draining();
    let here = || Ok("/var/run/docker.sock".into());
    let reached = Some("first/first-01234567");
    Bound::over_the_link_with(here(), config.path(), "first", reached)
        .expect("nothing has run there unconfined");
    crate::runnertaint::mark_pool(
        config.path(),
        "first",
        &crate::runnertaint::Marked::now(crate::runnertaint::Cause::Ran, None),
    )
    .unwrap();
    let refused = Bound::over_the_link_with(here(), config.path(), "first", reached).unwrap_err();
    assert!(refused.contains("without the sandbox"), "{refused}");
}

#[test]
fn a_link_whose_host_named_no_runner_is_refused_while_its_pool_has_one_draining() {
    let config = a_pool_with_a_runner_draining();
    let refused = Bound::over_the_link_with(
        Ok("/var/run/docker.sock".into()),
        config.path(),
        "first",
        None,
    )
    .unwrap_err();
    assert!(refused.contains("did not say which"), "{refused}");
}

#[test]
fn a_link_whose_host_named_no_runner_is_the_pools_runner_while_none_drains() {
    let config = a_pool_with_a_runner_draining();
    let path = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    let mut text: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    text["runners"].as_array_mut().unwrap().remove(0);
    std::fs::write(&path, text.to_string()).unwrap();

    let bound = Bound::over_the_link_with(
        Ok("/var/run/docker.sock".into()),
        config.path(),
        "first",
        None,
    )
    .unwrap();
    assert_eq!(bound.runner, "01JB0NEW00000000000000000000");
}

#[test]
fn a_runner_reached_that_is_not_kept_or_not_the_pools_or_not_yours_is_refused() {
    let config = a_pool_with_a_runner_draining();
    for reached in ["first/none", "other/first", "first", "other"] {
        assert!(
            Bound::over_the_link_with(
                Ok("/var/run/docker.sock".into()),
                config.path(),
                "first",
                Some(reached)
            )
            .is_err(),
            "{reached}"
        );
    }
    assert!(
        Bound::over_the_link_with(
            Ok("/var/run/docker.sock".into()),
            config.path(),
            "none",
            Some("none/first")
        )
        .is_err(),
        "a pool not kept"
    );
    let refused = Bound::over_the_link_with(
        Err("this machine's DOCKER_HOST is tcp://build-box.example:2376".into()),
        config.path(),
        "first",
        Some("first/first"),
    )
    .unwrap_err();
    assert!(refused.contains("sends no vault value there"), "{refused}");
}

/// Rewrites the runners file of `config` by `change`.
fn change_runners(config: &Path, change: impl FnOnce(&mut serde_json::Value)) {
    let path = crate::machine::dir(config).join(crate::machine::RUNNERS_FILE);
    let mut text: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut text);
    std::fs::write(&path, text.to_string()).unwrap();
}

/// A move's pool that is not ready says which way it is not (#3646), and one whose runners are
/// not shown to be yours says that, apart from the rest.
#[test]
fn a_pool_not_ready_for_a_new_chat_says_which_way_it_is_not() {
    let config = a_pool_with_a_runner_draining();
    let here = || Ok("/var/run/docker.sock".into());

    let bound = Bound::read_with(here(), config.path(), "first").unwrap();
    assert_eq!(
        bound.runner, "01JB0NEW00000000000000000000",
        "never the draining one"
    );

    assert_eq!(
        Bound::read_with(here(), config.path(), "none"),
        Err(Unbound::NotHere)
    );
    assert!(matches!(
        Bound::read_with(
            Err("this machine's DOCKER_HOST is tcp://build-box.example:2376".into()),
            config.path(),
            "first"
        ),
        Err(Unbound::NotYours(why)) if why.contains("tcp://build-box.example:2376")
    ));

    // Its new runner gone: only the draining one is left.
    change_runners(config.path(), |text| {
        text["runners"].as_array_mut().unwrap().remove(1);
    });
    assert_eq!(
        Bound::read_with(here(), config.path(), "first"),
        Err(Unbound::Draining)
    );

    // No runner at all of its image.
    change_runners(config.path(), |text| {
        text["runners"].as_array_mut().unwrap().clear();
    });
    assert_eq!(
        Bound::read_with(here(), config.path(), "first"),
        Err(Unbound::NoRunnerOfItsImage)
    );

    // A file that cannot be read says so, never to remove the pool (#3814).
    let path = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    std::fs::write(&path, "not json").unwrap();
    assert!(matches!(
        Bound::read_with(here(), config.path(), "first"),
        Err(Unbound::Unread(_))
    ));
}

/// **A pool on another machine is never sent a vault value** (#6266, ADR 0123 §5): whatever this
/// machine's own engine is, until the person's mark (#6271). Its chats still move there, as a
/// Docker pool's do (§1).
#[test]
fn a_pool_on_another_machine_is_sent_no_vault_value_and_chats_still_move_there() {
    let config = a_pool_with_a_runner_draining();
    change_runners(config.path(), |text| {
        let pool = &mut text["pools"][0];
        pool["kind"] = "remote-docker".into();
        pool["route"] = "ssh://me@build-box/var/run/docker.sock".into();
        pool["pin"] = serde_json::json!({
            "hostKey": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
            "engine": "ABCD",
        });
    });
    let sent = Bound::over_the_link_with(
        Ok("/var/run/docker.sock".into()),
        config.path(),
        "first",
        None,
    );
    assert!(
        matches!(&sent, Err(why) if why.contains("on another machine") && why.contains("no vault value")),
        "{sent:?}"
    );
    assert!(Bound::read_with(Ok("/var/run/docker.sock".into()), config.path(), "first").is_ok());
}

const HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n";

/// **A pool `name` on another machine, reached over SSH and pinned to engine `engine`**, its one
/// runner `<name>/<name>`, marked owned for that pin where `owned` (#6271).
fn a_pool_on_another_machine(name: &str, engine: &str, owned: bool) -> tempfile::TempDir {
    let config = a_pool_with_a_runner_draining();
    change_runners(config.path(), |text| {
        let pool = &mut text["pools"][0];
        pool["name"] = name.into();
        pool["kind"] = "remote-docker".into();
        pool["route"] = "ssh://me@build-box/var/run/docker.sock".into();
        pool["pin"] = serde_json::json!({ "hostKey": HOST_KEY, "engine": engine });
        if owned {
            pool["owned"] = pool["pin"].clone();
        }
        let runners = text["runners"].as_array_mut().unwrap();
        runners.remove(1);
        runners[0]["name"] = name.into();
        runners[0].as_object_mut().unwrap().remove("draining");
    });
    config
}

/// **A marked pool on another machine's runner may be sent a value, bound to its pin** (#6271,
/// ADR 0123 §5): whatever this machine's own engine is, since it is not the one its runner runs
/// on, and the Ask names the machine as pinned.
#[test]
fn a_marked_pool_on_another_machine_is_bound_to_its_pin_whatever_this_machines_engine_is() {
    let config = a_pool_on_another_machine("marked-box", "ABCD", true);
    let reached = Some("marked-box/marked-box");
    let bound = Bound::over_the_link_with(
        Err("purlis finds no Docker engine on this machine".to_owned()),
        config.path(),
        "marked-box",
        reached,
    )
    .unwrap();
    let key = crate::sshroute::HostKey::parse(HOST_KEY).unwrap();
    assert!(bound.engine.contains("build-box"), "{}", bound.engine);
    assert!(
        bound.engine.contains(&key.fingerprint()),
        "{}",
        bound.engine
    );
    assert!(bound.engine.contains("ABCD"), "{}", bound.engine);
    assert_eq!(bound.runner, "01JB0DRAINING000000000000000");
}

/// **The opt-in is bound to the pin** (#6271): the same pool and runner pinned to another engine
/// is another bound, so an opt-in given before a pin change asks again.
#[test]
fn a_pool_on_another_machine_pinned_again_is_another_bound() {
    let one = a_pool_on_another_machine("pinned-box", "ABCD", true);
    let two = a_pool_on_another_machine("pinned-box", "WXYZ", true);
    let bound = |config: &tempfile::TempDir| {
        Bound::over_the_link_with(
            Ok("/var/run/docker.sock".into()),
            config.path(),
            "pinned-box",
            Some("pinned-box/pinned-box"),
        )
        .unwrap()
    };
    let (one, two) = (bound(&one), bound(&two));
    assert_eq!(one.runner, two.runner);
    assert_ne!(one.engine, two.engine);
    let opt_ins = OptIns::default();
    opt_ins.allow("steward", "forge", "shop", one);
    assert_eq!(
        opt_ins.standing("steward", "forge", &two),
        Standing::Changed
    );
}

/// **An unmarked pool on another machine is sent nothing, and the chat is told why and how the
/// person marks it** (#6271): not yours, never to be asked again for now.
#[test]
fn an_unmarked_pool_on_another_machine_is_sent_nothing_and_says_how_to_mark_it() {
    let config = a_pool_on_another_machine("unmarked-box", "ABCD", false);
    let sent = Bound::over_the_link_with_kinded(
        Ok("/var/run/docker.sock".into()),
        config.path(),
        "unmarked-box",
        Some("unmarked-box/unmarked-box"),
    );
    let Err(NotSent::NotYours(why)) = &sent else {
        panic!("{sent:?}");
    };
    assert!(why.contains("another machine"), "{why}");
    assert!(why.contains("no vault value"), "{why}");
    assert!(why.contains("Who can sign in to build-box?"), "{why}");
    assert!(
        why.contains("in Settings › Pools, answer Who can sign in to build-box? on its row"),
        "{why}"
    );
}

/// **Where this machine's records of its pools do not read, nothing is known of the pool**
/// (#6271): not sent, and unconfirmed (try again), never "not yours", which a chat would take as
/// the person's final word.
#[test]
fn a_pool_whose_records_do_not_read_is_unconfirmed_not_refused_as_not_yours() {
    let config = a_pool_on_another_machine("unread-box", "ABCD", true);
    std::fs::write(
        crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE),
        "{ not json",
    )
    .unwrap();
    let sent = Bound::over_the_link_with_kinded(
        Err("purlis finds no Docker engine on this machine".to_owned()),
        config.path(),
        "unread-box",
        Some("unread-box/unread-box"),
    );
    assert!(matches!(&sent, Err(NotSent::Unconfirmed(_))), "{sent:?}");
}

/// **A marked pool whose pin no longer holds is sent nothing** (#6270, #6271): the change found
/// by a run, until the person trusts the machine again.
#[test]
fn a_marked_pool_on_another_machine_whose_pin_changed_is_sent_nothing() {
    let config = a_pool_on_another_machine("changed-box", "ABCD", true);
    let sent = || {
        Bound::over_the_link_with_kinded(
            Ok("/var/run/docker.sock".into()),
            config.path(),
            "changed-box",
            Some("changed-box/changed-box"),
        )
    };
    assert!(sent().is_ok());
    let key = crate::sshroute::HostKey::parse(HOST_KEY).unwrap();
    let other = crate::sshroute::HostKey::parse(
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIB4FjtV1Gw3x8aKkx0vZ6m1XzjF7gZbJ0sqvM2Wl3e7k",
    )
    .unwrap();
    crate::poolsetup::pinchange::found(
        "changed-box",
        &crate::sshroute::connect::Finding::KeyChanged {
            host: "build-box".into(),
            pinned: key,
            now: other,
        },
    );
    let refused = sent();
    crate::poolsetup::pinchange::holds("changed-box");
    let Err(NotSent::NotYours(why)) = &refused else {
        panic!("{refused:?}");
    };
    assert!(why.contains("no vault value"), "{why}");
    assert!(sent().is_ok(), "trusted again");
}

/// **A socket forwarded from another machine by anything but this kind is not this machine's**
/// (#6271, ADR 0123 §5): a Docker pool on the window's engine stays refused where that engine is
/// `ssh://` or `tcp://`, however a pool on another machine is marked.
#[test]
fn a_local_pool_on_an_engine_elsewhere_is_refused_though_a_pool_on_another_machine_is_marked() {
    let config = a_pool_with_a_runner_draining();
    crate::runners::record_pool(
        config.path(),
        &Pool::new("marked-elsewhere", image('a'), Set::default())
            .unwrap()
            .on(Some(crate::runners::Remote {
                route: crate::sshroute::Route::parse("ssh://me@build-box/var/run/docker.sock")
                    .unwrap(),
                pin: crate::sshroute::Pin {
                    host_key: crate::sshroute::HostKey::parse(HOST_KEY).unwrap(),
                    engine: crate::sshroute::EnginePin::Docker("ABCD".to_owned()),
                },
            })),
    )
    .unwrap();
    crate::runners::set_remote_owned(
        config.path(),
        "marked-elsewhere",
        true,
        &serde_json::json!({ "hostKey": HOST_KEY, "engine": "ABCD" }),
    )
    .unwrap();
    for host in ["ssh://me@build-box", "tcp://build-box:2376"] {
        let engine = crate::dockerpool::settings::engine_on_this_machine(
            Some(host),
            &crate::dockerpool::settings::Places {
                home: None,
                tmp: None,
                runtime: None,
                system: Path::new("/var/run/docker.sock"),
            },
        );
        let sent = Bound::over_the_link_with(engine, config.path(), "first", Some("first/first"));
        assert!(
            matches!(&sent, Err(why) if why.contains("no vault value")),
            "{host}: {sent:?}"
        );
    }
}

// An opt-in that survives a restart (#7190 item 2).

/// Where the answers are kept: in purlis's own folder of the config folder `config`.
fn in_config(config: &Path) -> std::path::PathBuf {
    crate::machine::dir(config).join(IN_CONFIG)
}

fn after_a_restart(config: &Path) -> OptIns {
    OptIns::stored_in(config)
}

#[test]
fn an_opt_in_survives_a_restart_on_this_machine() {
    let config = tempfile::tempdir().unwrap();
    OptIns::stored_in(config.path()).allow(
        "steward",
        "id-shop",
        "shop",
        bound("builds", "d1", "i1"),
    );

    assert_eq!(
        after_a_restart(config.path()).standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Allowed
    );
}

#[test]
fn every_binding_of_a_kept_opt_in_asks_again_when_it_changes() {
    let config = tempfile::tempdir().unwrap();
    let then = bound("builds", "d1", "i1");
    OptIns::stored_in(config.path()).allow("steward", "id-shop", "shop", then.clone());
    let restarted = after_a_restart(config.path());

    let changed: [(&str, Bound); 7] = [
        (
            "the pool's definition",
            Bound {
                definition: "d2".into(),
                ..then.clone()
            },
        ),
        (
            "the pool's image",
            Bound {
                image: "i2".into(),
                ..then.clone()
            },
        ),
        (
            "the runner's device",
            Bound {
                runner: "01JB0OTHERRUNNER00000000000".into(),
                ..then.clone()
            },
        ),
        (
            "the runner's pinned key",
            Bound {
                runner_key: "cd".repeat(32),
                ..then.clone()
            },
        ),
        (
            "the runner's image",
            Bound {
                runner_image: "i9".into(),
                ..then.clone()
            },
        ),
        (
            "the engine, which is the pin with the person's mark",
            Bound {
                engine: "ssh://other, host key 99".into(),
                ..then.clone()
            },
        ),
        (
            "the cluster pod",
            Bound {
                pod: "uid-2".into(),
                ..then.clone()
            },
        ),
    ];
    for (what, now) in changed {
        assert_eq!(
            restarted.standing("steward", "id-shop", &now),
            Standing::Changed,
            "{what} changed: ask again"
        );
    }
    // The persona, the login and the pool are the key: another is asked apart.
    assert_eq!(
        restarted.standing("reviewer", "id-shop", &then),
        Standing::Unasked
    );
    assert_eq!(
        restarted.standing("steward", "id-bank", &then),
        Standing::Unasked
    );
    assert_eq!(
        restarted.standing("steward", "id-shop", &bound("tests", "d1", "i1")),
        Standing::Unasked
    );
    assert_eq!(
        restarted.standing("steward", "id-shop", &then),
        Standing::Allowed
    );
}

#[test]
fn taking_back_the_mark_or_forgetting_the_pool_takes_the_kept_opt_in_away() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));
    opt_ins.allow("steward", "id-shop", "shop", bound("tests", "d1", "i1"));

    opt_ins.forget_pool("builds").unwrap();

    let restarted = after_a_restart(config.path());
    assert_eq!(
        restarted.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked
    );
    assert_eq!(
        restarted.standing("steward", "id-shop", &bound("tests", "d1", "i1")),
        Standing::Allowed
    );
}

#[test]
fn the_granted_list_shows_each_opt_in_and_remove_takes_it_away_for_good() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));

    assert_eq!(
        after_a_restart(config.path()).granted(),
        [Granted {
            persona: "steward".into(),
            login: "id-shop".into(),
            name: "shop".into(),
            pool: "builds".into(),
            bound: bound("builds", "d1", "i1"),
        }]
    );
    assert!(opt_ins.remove("steward", "id-shop", "builds").unwrap());
    assert!(
        !opt_ins.remove("steward", "id-shop", "builds").unwrap(),
        "once"
    );

    let restarted = after_a_restart(config.path());
    assert!(restarted.granted().is_empty());
    assert_eq!(
        restarted.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked,
        "the next login asks"
    );
}

#[test]
fn keeping_a_login_off_is_for_this_run_and_it_supersedes_a_kept_opt_in() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));

    opt_ins
        .keep_off("steward", "id-shop", "shop", bound("builds", "d1", "i1"))
        .unwrap();

    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::KeptOff
    );
    assert_eq!(
        after_a_restart(config.path()).standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked,
        "a refusal is not kept, and the opt-in it replaced is gone: the person is asked"
    );
}

#[test]
fn the_kept_file_is_this_machines_private_and_holds_no_value() {
    let config = tempfile::tempdir().unwrap();
    OptIns::stored_in(config.path()).allow(
        "steward",
        "id-shop",
        "shop",
        bound("builds", "d1", "i1"),
    );

    let file = in_config(config.path());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let text = std::fs::read_to_string(&file).unwrap();
    for field in ["persona", "login", "pool", "definition", "image", "engine"] {
        assert!(text.contains(field), "{field} is bound: {text}");
    }
    for never in ["password", "secret", "token", "value"] {
        assert!(!text.to_lowercase().contains(never), "{never} in {text}");
    }
    assert!(
        !config.path().join("plane").exists()
            && file.starts_with(crate::machine::dir(config.path()))
            && IN_CONFIG.starts_with(crate::sandbox::local::MACHINE_GRANTS)
            && !config.path().join(IN_CONFIG).exists(),
        "purlis's own folder of this machine's config folder, never a plane"
    );
}

#[test]
fn a_file_that_does_not_read_asks_again_and_a_link_is_never_followed() {
    let config = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(crate::machine::dir(config.path()).join("sandbox-grants")).unwrap();
    std::fs::write(in_config(config.path()), "not json").unwrap();
    assert_eq!(
        after_a_restart(config.path()).standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked
    );

    #[cfg(unix)]
    {
        let elsewhere = tempfile::tempdir().unwrap();
        OptIns::stored_in(elsewhere.path()).allow(
            "steward",
            "id-shop",
            "shop",
            bound("builds", "d1", "i1"),
        );
        let link = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(crate::machine::dir(link.path()).join("sandbox-grants")).unwrap();
        std::os::unix::fs::symlink(in_config(elsewhere.path()), in_config(link.path())).unwrap();
        assert_eq!(
            after_a_restart(link.path()).standing(
                "steward",
                "id-shop",
                &bound("builds", "d1", "i1")
            ),
            Standing::Unasked
        );
    }
}

#[test]
fn windows_writing_at_once_lose_none_of_each_others_opt_ins() {
    // About the file's lock, with no seals: a test's keyring is each thread's own, so one
    // writer here would not see the anchor another kept.
    crate::enforcement::set_in_the_app_for_this_test(false);
    let config = tempfile::tempdir().unwrap();
    std::thread::scope(|scope| {
        for n in 0..16 {
            let config = config.path();
            scope.spawn(move || {
                crate::enforcement::set_in_the_app_for_this_test(false);
                // Each its own holder over the one file, as two windows are.
                OptIns::stored_in(config).allow(
                    "steward",
                    &format!("id-{n}"),
                    "shop",
                    bound("builds", "d1", "i1"),
                );
            });
        }
    });

    let restarted = after_a_restart(config.path());
    for n in 0..16 {
        assert_eq!(
            restarted.standing("steward", &format!("id-{n}"), &bound("builds", "d1", "i1")),
            Standing::Allowed,
            "id-{n} was dropped by another writer"
        );
    }
    let left: Vec<_> = std::fs::read_dir(crate::machine::dir(config.path()).join("sandbox-grants"))
        .unwrap()
        .flatten()
        .filter(|one| crate::rewrite::temp_of(&one.file_name().to_string_lossy()).is_some())
        .collect();
    assert!(left.is_empty(), "a temp file was left: {left:?}");
}

#[test]
fn a_store_another_process_holds_is_never_written_unlocked() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-first", "shop", bound("builds", "d1", "i1"));
    let before = std::fs::read(in_config(config.path())).unwrap();
    let other = crate::filelock::beside(
        &in_config(config.path()),
        std::time::Duration::from_secs(1),
        "the test",
    )
    .unwrap();

    let refused = opt_ins.update(std::time::Duration::from_millis(60), |_, _| true, None);

    assert_eq!(refused.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(
        std::fs::read(in_config(config.path())).unwrap(),
        before,
        "nothing was written"
    );
    drop(other);
}

#[test]
fn a_remove_the_store_could_not_take_is_answered_and_the_opt_in_no_longer_applies() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));
    let other = crate::filelock::beside(
        &in_config(config.path()),
        std::time::Duration::from_secs(1),
        "the test",
    )
    .unwrap();

    let busy = opt_ins.remove_within(
        std::time::Duration::from_millis(60),
        "steward",
        "id-shop",
        "builds",
    );

    let busy = busy.unwrap_err();

    assert!(
        busy.lasting,
        "the lock was not given, and the keyring no longer vouches for the file"
    );
    drop(other);
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked,
        "and the opt-in no longer applies in this run"
    );
}

// A removal the store could not take is answered, and the opt-in no longer applies (#7190).

fn held_by_another_process(config: &Path) -> crate::filelock::Held {
    crate::filelock::beside(
        &in_config(config),
        std::time::Duration::from_secs(1),
        "the test",
    )
    .unwrap()
}

#[test]
fn a_forgotten_pool_whose_store_was_busy_is_answered_and_its_opt_in_no_longer_applies() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));
    opt_ins.allow("steward", "id-shop", "shop", bound("tests", "d1", "i1"));
    let other = held_by_another_process(config.path());

    let busy = opt_ins.forget_pool_within(std::time::Duration::from_millis(60), "builds");

    assert!(
        busy.expect_err("the failure is answered, not swallowed")
            .lasting,
        "and it holds after a restart"
    );
    drop(other);
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Unasked,
        "it no longer applies"
    );
    assert!(
        opt_ins.granted().iter().all(|one| one.pool != "builds"),
        "and the Granted list does not show it"
    );
    assert_eq!(
        after_a_restart(config.path()).standing("steward", "id-shop", &bound("tests", "d1", "i1")),
        Standing::Unasked,
        "the file could not be changed, so every kept answer is asked again"
    );
}

#[test]
fn an_opt_in_given_again_after_a_failed_removal_applies() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));
    let other = held_by_another_process(config.path());
    opt_ins
        .forget_pool_within(std::time::Duration::from_millis(60), "builds")
        .unwrap_err();
    drop(other);

    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));

    assert_eq!(
        after_a_restart(config.path()).standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::Allowed,
        "a new yes is a new opt-in, which the old removal does not name"
    );
}

#[test]
fn keeping_a_login_off_where_the_store_was_busy_is_answered_and_the_old_opt_in_does_not_return() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", bound("builds", "d1", "i1"));
    let other = held_by_another_process(config.path());

    let busy = opt_ins.keep_off_within(
        std::time::Duration::from_millis(60),
        "steward",
        "id-shop",
        "shop",
        bound("builds", "d1", "i1"),
    );

    assert!(busy.unwrap_err().lasting, "it holds after a restart");
    drop(other);
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &bound("builds", "d1", "i1")),
        Standing::KeptOff,
        "the refusal stands for this run"
    );
    assert!(
        opt_ins.granted().is_empty(),
        "and the opt-in it replaced does not apply"
    );
}

#[test]
fn the_granted_list_shows_the_declared_name_and_names_the_identity_to_remove_by() {
    let config = tempfile::tempdir().unwrap();
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "3f9c1d2e7a", "shop", bound("builds", "d1", "i1"));

    let granted = after_a_restart(config.path()).granted();

    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].name, "shop", "what the person reads");
    assert_eq!(granted[0].login, "3f9c1d2e7a", "what Remove names it by");
}

/// One kept opt-in, and the config folder it is kept in.
fn one_kept_opt_in() -> tempfile::TempDir {
    let config = tempfile::tempdir().unwrap();
    OptIns::stored_in(config.path()).allow(
        "steward",
        "id-shop",
        "shop",
        bound("builds", "d1", "i1"),
    );
    config
}

#[test]
fn an_opt_in_another_process_removed_is_not_applied_by_this_one() {
    let config = one_kept_opt_in();
    let this = OptIns::stored_in(config.path());
    let other = OptIns::stored_in(config.path());
    let now = bound("builds", "d1", "i1");
    assert_eq!(this.standing("steward", "id-shop", &now), Standing::Allowed);

    other.remove("steward", "id-shop", "builds").unwrap();

    assert_eq!(this.standing("steward", "id-shop", &now), Standing::Unasked);
    assert!(this.granted().is_empty());
}

#[test]
fn a_yes_another_process_gave_after_this_ones_refusal_is_seen() {
    let config = tempfile::tempdir().unwrap();
    let this = OptIns::stored_in(config.path());
    let now = bound("builds", "d1", "i1");
    this.keep_off("steward", "id-shop", "shop", now.clone())
        .unwrap();
    assert_eq!(this.standing("steward", "id-shop", &now), Standing::KeptOff);

    OptIns::stored_in(config.path()).allow("steward", "id-shop", "shop", now.clone());

    assert_eq!(
        this.standing("steward", "id-shop", &now),
        Standing::Allowed,
        "the store is looked at before this run's memory"
    );
}

// The person's mark is bound to the opt-in (#7190: "the pin with the person's mark").

#[test]
fn taking_the_mark_back_or_changing_it_asks_again() {
    let config = tempfile::tempdir().unwrap();
    let then = Bound {
        marked: true,
        ..bound("builds", "d1", "i1")
    };
    OptIns::stored_in(config.path()).allow("steward", "id-shop", "shop", then.clone());
    let restarted = after_a_restart(config.path());

    let unmarked = Bound {
        marked: false,
        ..then.clone()
    };

    assert_eq!(
        restarted.standing("steward", "id-shop", &unmarked),
        Standing::Changed
    );
    assert_eq!(
        restarted.standing("steward", "id-shop", &then),
        Standing::Allowed
    );
}

#[test]
fn a_pools_bound_names_its_mark_where_it_has_one() {
    let config = a_pool_on_another_machine("marked-box", "ABCD", true);
    let marked = Bound::over_the_link_with(
        Err("purlis finds no Docker engine on this machine".to_owned()),
        config.path(),
        "marked-box",
        Some("marked-box/marked-box"),
    )
    .unwrap();

    assert!(marked.marked, "the person's mark is part of what is bound");
}

// A standing Allow of a persona's tool on a pool (#3409).

fn used<'a>(project: &'a Path, vault: &'a str, declared: &'a str) -> ToolUse<'a> {
    ToolUse {
        project,
        persona: "devops",
        tool: "kubectl",
        vault,
        declared,
    }
}

#[test]
fn a_tools_standing_allow_survives_a_restart_for_its_project_persona_tool_and_pool_alone() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    let opt_ins = OptIns::stored_in(config.path());
    assert_eq!(
        opt_ins.tool_standing(&kubectl, &then),
        ToolStanding::Unasked
    );

    assert_eq!(
        opt_ins.allow_tool(&kubectl, then.clone(), 1_800_000_000),
        ToolAllow::Kept
    );

    let restarted = after_a_restart(config.path());
    assert_eq!(
        restarted.tool_standing(&kubectl, &then),
        ToolStanding::Allowed { at: 1_800_000_000 }
    );
    let other = tempfile::tempdir().unwrap();
    for asked in [
        ToolUse {
            persona: "steward",
            ..kubectl
        },
        ToolUse {
            tool: "helm",
            ..kubectl
        },
        ToolUse {
            project: other.path(),
            ..kubectl
        },
    ] {
        assert_eq!(
            restarted.tool_standing(&asked, &then),
            ToolStanding::Unasked
        );
    }
    assert_eq!(
        restarted.tool_standing(&kubectl, &bound("tests", "d1", "i1")),
        ToolStanding::Unasked
    );
    assert!(restarted.granted().is_empty(), "it is no login");
    assert_eq!(restarted.tool_grants(project.path()).len(), 1);
    assert!(restarted.tool_grants(other.path()).is_empty());
}

#[test]
fn every_binding_of_a_standing_allow_asks_again_and_names_what_changed() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    assert_eq!(
        OptIns::stored_in(config.path()).allow_tool(&kubectl, then.clone(), 7),
        ToolAllow::Kept
    );
    let restarted = after_a_restart(config.path());
    let changed_in = |used: &ToolUse<'_>, now: &Bound| match restarted.tool_standing(used, now) {
        ToolStanding::Changed { at: 7, changed } => changed,
        other => panic!("asked again: {other:?}"),
    };

    for (now, names) in [
        (
            Bound {
                definition: "d2".into(),
                ..then.clone()
            },
            Thing::Definition,
        ),
        (
            Bound {
                image: "i2".into(),
                definition: "d2".into(),
                ..then.clone()
            },
            Thing::Image,
        ),
        (
            Bound {
                runner_key: "cd".repeat(32),
                ..then.clone()
            },
            Thing::Runner,
        ),
        (
            Bound {
                engine: "ssh://other".into(),
                ..then.clone()
            },
            Thing::Engine,
        ),
        (
            Bound {
                marked: true,
                ..then.clone()
            },
            Thing::Mark,
        ),
    ] {
        assert_eq!(changed_in(&kubectl, &now), [names]);
    }
    assert_eq!(
        changed_in(&used(project.path(), "cluster", "digest-2"), &then),
        [Thing::Declaration]
    );
    assert_eq!(
        changed_in(&used(project.path(), "other", "digest-2"), &then),
        [Thing::Vault]
    );
}

#[test]
fn allowing_a_changed_tool_again_replaces_the_old_allow_and_remove_takes_it_away() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let opt_ins = OptIns::stored_in(config.path());
    let kubectl = used(project.path(), "cluster", "digest-1");
    assert_eq!(
        opt_ins.allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::Kept
    );
    assert_eq!(
        opt_ins.allow_tool(&kubectl, bound("ci", "d2", "i2"), 2),
        ToolAllow::Kept
    );

    assert_eq!(opt_ins.tool_grants(project.path()).len(), 1);
    assert!(
        opt_ins
            .remove_tool(project.path(), "devops", "kubectl", "ci")
            .unwrap()
    );

    assert_eq!(
        after_a_restart(config.path()).tool_standing(&kubectl, &bound("ci", "d2", "i2")),
        ToolStanding::Unasked
    );
}

#[test]
fn forgetting_a_pool_takes_its_tools_standing_allows_away() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let opt_ins = OptIns::stored_in(config.path());
    let kubectl = used(project.path(), "cluster", "digest-1");
    assert_eq!(
        opt_ins.allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::Kept
    );

    opt_ins.forget_pool("ci").unwrap();

    assert!(
        after_a_restart(config.path())
            .tool_grants(project.path())
            .is_empty()
    );
}

#[test]
fn an_allow_the_store_could_not_take_is_listed_as_held_for_this_run_only() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let kubectl = used(project.path(), "cluster", "digest-1");

    let nowhere = OptIns::default();
    assert_eq!(
        nowhere.allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::ForThisRun
    );
    let held = nowhere.tool_grants(project.path());
    assert_eq!(held.len(), 1);
    assert!(
        !held[0].lasting,
        "held in memory: for this run of the app only"
    );

    let kept = OptIns::stored_in(config.path());
    assert_eq!(
        kept.allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::Kept
    );
    assert!(kept.tool_grants(project.path())[0].lasting);
}

#[test]
fn forgetting_a_project_takes_its_tools_standing_allows_away_and_leaves_the_rest() {
    let config = tempfile::tempdir().unwrap();
    let (gone, kept) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let opt_ins = OptIns::stored_in(config.path());
    let on_gone = used(gone.path(), "cluster", "digest-1");
    let on_kept = used(kept.path(), "cluster", "digest-1");
    assert_eq!(
        opt_ins.allow_tool(&on_gone, bound("ci", "d1", "i1"), 1),
        ToolAllow::Kept
    );
    assert_eq!(
        opt_ins.allow_tool(&on_kept, bound("ci", "d1", "i1"), 2),
        ToolAllow::Kept
    );
    opt_ins.allow("devops", "id-shop", "shop", bound("ci", "d1", "i1"));

    opt_ins.forget_project(gone.path()).unwrap();

    let restarted = after_a_restart(config.path());
    assert!(restarted.tool_grants(gone.path()).is_empty());
    assert_eq!(
        restarted.tool_grants(kept.path()).len(),
        1,
        "another project's stays"
    );
    assert_eq!(
        restarted.granted().len(),
        1,
        "a login's opt-in is every project's, and stays"
    );
}

#[test]
fn forgetting_a_project_on_this_machine_takes_its_tools_standing_allows_away() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let kubectl = used(project.path(), "cluster", "digest-1");
    assert_eq!(
        OptIns::stored_in(config.path()).allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::Kept
    );

    crate::machine::forget_project(config.path(), project.path()).unwrap();

    assert!(
        after_a_restart(config.path())
            .tool_grants(project.path())
            .is_empty()
    );
}

/// #9840: forgetting an open project goes through the app's holder of its answers, so an Allow
/// it holds for this run only goes with it, as a kept one does.
#[test]
fn forgetting_a_project_through_its_holder_takes_an_allow_held_for_this_run_away_too() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let kubectl = used(project.path(), "cluster", "digest-1");
    let live = OptIns::default();
    assert_eq!(
        live.allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::ForThisRun,
        "nowhere to keep it: held for this run only"
    );
    assert_eq!(live.tool_grants(project.path()).len(), 1);

    crate::machine::forget_project_with(config.path(), project.path(), &live).unwrap();

    assert!(live.tool_grants(project.path()).is_empty());
    assert!(matches!(
        live.tool_standing(&kubectl, &bound("ci", "d1", "i1")),
        ToolStanding::Unasked
    ));
}

/// #9840: a project re-pointed with Locate leaves no Allow under the path it was at, as its
/// approval is not carried to the folder found.
#[cfg(unix)]
#[test]
fn a_located_project_leaves_no_tool_allow_under_the_path_it_was_at() {
    let (config, planes) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a_plane = |at: &Path| {
        std::fs::create_dir_all(at.join("workspaces").join("ide")).unwrap();
        std::fs::write(at.join(crate::plane::MANIFEST), "").unwrap();
        at.canonicalize().unwrap()
    };
    let gone = a_plane(&planes.path().join("was"));
    crate::machine::update(config.path(), |store| {
        store.remember(&gone, 1);
    })
    .unwrap();
    let kubectl = used(&gone, "cluster", "digest-1");
    assert_eq!(
        OptIns::stored_in(config.path()).allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::Kept
    );
    let moved = planes.path().join("now");
    std::fs::rename(&gone, &moved).unwrap();
    let moved = moved.canonicalize().unwrap();

    crate::machine::locate_project(config.path(), &gone, &moved).unwrap();

    let restarted = after_a_restart(config.path());
    assert!(restarted.tool_grants(&gone).is_empty(), "the old path's");
    assert!(restarted.tool_grants(&moved).is_empty(), "nor carried over");
}

/// #9840: a project that only aged out of this machine's recents was never forgotten, so its
/// Always allow is kept; one forgotten and then opened again keeps its own too.
#[test]
fn an_always_allow_of_a_project_aged_out_of_the_recents_or_opened_again_is_kept() {
    let config = tempfile::tempdir().unwrap();
    let (aged, again, other) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let (aged, again) = (
        aged.path().canonicalize().unwrap(),
        again.path().canonicalize().unwrap(),
    );
    // The store names other projects alone: `aged` is in none of its recents.
    crate::machine::update(config.path(), |store| {
        store.remember(&other.path().canonicalize().unwrap(), 1);
        store.remember(&again, 2);
    })
    .unwrap();
    let live = OptIns::stored_in(config.path());
    assert_eq!(
        live.allow_tool(
            &used(&aged, "cluster", "digest-1"),
            bound("ci", "d1", "i1"),
            1
        ),
        ToolAllow::Kept
    );

    crate::machine::forget_project_with(config.path(), &again, &live).unwrap();
    crate::machine::update(config.path(), |store| {
        store.remember(&again, 3);
    })
    .unwrap();
    assert_eq!(
        live.allow_tool(
            &used(&again, "cluster", "digest-1"),
            bound("ci", "d1", "i1"),
            4
        ),
        ToolAllow::Kept
    );
    let restarted = after_a_restart(config.path());
    assert_eq!(restarted.tool_grants(&aged).len(), 1);
    assert_eq!(restarted.tool_grants(&again).len(), 1);
}

/// #9840: an Always allow being kept while its project is forgotten on this machine takes
/// none, kept or held: the forget is never undone by the press that came before it.
#[test]
fn an_always_allow_kept_after_its_project_was_forgotten_takes_none() {
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = project.path().canonicalize().unwrap();
    crate::machine::update(config.path(), |store| {
        store.remember(&root, 1);
    })
    .unwrap();
    let live = OptIns::stored_in(config.path());
    crate::machine::forget_project_with(config.path(), &root, &live).unwrap();

    let kubectl = used(&root, "cluster", "digest-1");
    assert_eq!(
        live.allow_tool(&kubectl, bound("ci", "d1", "i1"), 1),
        ToolAllow::Forgotten
    );
    assert!(
        live.tool_grants(&root).is_empty(),
        "nothing held for this run"
    );
    assert!(
        after_a_restart(config.path()).tool_grants(&root).is_empty(),
        "nothing kept"
    );
}

// In the app, only what the app sealed counts.

struct InTheApp;

impl InTheApp {
    fn new() -> Self {
        crate::secrets::seal::forget_kept_for_this_test();
        crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
        crate::enforcement::set_in_the_app_for_this_test(true);
        InTheApp
    }
}

impl Drop for InTheApp {
    fn drop(&mut self) {
        crate::enforcement::set_in_the_app_for_this_test(false);
        crate::secrets::seal::set_for_this_test(None);
    }
}

#[test]
fn the_sets_anchor_kind_is_the_one_its_live_list_is_kept_under() {
    assert_eq!(
        crate::poollogins::ANCHOR_KIND,
        crate::secrets::sealed_set::anchor_kind("pool-allows")
    );
}

#[test]
fn in_the_app_a_tools_allow_a_new_seal_key_broke_asks_again_saying_so() {
    let _app = InTheApp::new();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    assert_eq!(
        OptIns::stored_in(config.path()).allow_tool(&kubectl, then.clone(), 1_800_000_000),
        ToolAllow::Kept
    );

    crate::secrets::seal::set_foreign_for_this_test(true);
    assert!(crate::sandbox::local::renew_seal_key().expect("a new key"));

    assert_eq!(
        OptIns::stored_in(config.path()).tool_standing(&kubectl, &then),
        ToolStanding::Changed {
            at: 1_800_000_000,
            changed: vec![Thing::SealKey]
        }
    );
    assert_eq!(
        OptIns::stored_in(config.path()).tool_standing(
            &ToolUse {
                tool: "helm",
                ..kubectl
            },
            &then
        ),
        ToolStanding::Unasked,
        "only a tool that had an Allow is told one broke"
    );
}

/// #9838: a login's opt-in a new seal key broke asks again saying so, before the set is written
/// and after, and is never an opt-in; one that stopped counting for any other reason says none.
#[test]
fn in_the_app_a_logins_opt_in_a_new_seal_key_broke_asks_again_saying_so() {
    let _app = InTheApp::new();
    let config = tempfile::tempdir().unwrap();
    let then = bound("ci", "d1", "i1");
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", then.clone());
    opt_ins.allow("steward", "id-mail", "mail", then.clone());
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &then),
        Standing::Allowed
    );

    crate::secrets::seal::set_foreign_for_this_test(true);
    assert!(crate::sandbox::local::renew_seal_key().expect("a new key"));

    let opt_ins = after_a_restart(config.path());
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &then),
        Standing::NewSealKey
    );
    assert_eq!(
        opt_ins.standing("steward", "id-other", &then),
        Standing::Unasked,
        "only a login that was opted in is told one broke"
    );
    // The person opts the shop login in again: the set's first write since the new key.
    opt_ins.allow("steward", "id-shop", "shop", then.clone());

    let opt_ins = after_a_restart(config.path());
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &then),
        Standing::Allowed
    );
    assert_eq!(
        opt_ins.standing("steward", "id-mail", &then),
        Standing::NewSealKey,
        "the second opt-in the key broke still says why after the write"
    );
    assert_eq!(
        opt_ins
            .granted()
            .iter()
            .map(|one| one.login.as_str())
            .collect::<Vec<_>>(),
        vec!["id-shop"],
        "what a new key broke is no opt-in in the list"
    );
    assert_eq!(
        opt_ins.standing("steward", "id-mail", &bound("ci", "d2", "i1")),
        Standing::NewSealKey,
        "it asks again whatever the pool is now, and never says the pool changed"
    );
    opt_ins
        .keep_off("steward", "id-mail", "mail", then.clone())
        .unwrap();
    assert_eq!(
        after_a_restart(config.path()).standing("steward", "id-mail", &then),
        Standing::Unasked,
        "kept off: its note goes with it"
    );
}

/// #9838: after a new key's first write, a login entry put back unsealed is no opt-in the key
/// broke, and asks again with no reason.
#[test]
fn in_the_app_after_a_new_keys_first_write_a_login_put_back_is_never_said_to_be_the_keys() {
    let _app = InTheApp::new();
    let config = tempfile::tempdir().unwrap();
    let then = bound("ci", "d1", "i1");
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", then.clone());
    let file = in_config(config.path());
    let older = std::fs::read(&file).unwrap();
    opt_ins.remove("steward", "id-shop", "ci").unwrap();

    crate::secrets::seal::set_foreign_for_this_test(true);
    assert!(crate::sandbox::local::renew_seal_key().expect("a new key"));
    opt_ins.allow("steward", "id-mail", "mail", then.clone());
    std::fs::write(&file, older).unwrap();

    assert_eq!(
        after_a_restart(config.path()).standing("steward", "id-shop", &then),
        Standing::Unasked
    );
}

#[test]
fn in_the_app_every_tool_allow_a_new_seal_key_broke_says_so_after_the_set_is_written_again() {
    let _app = InTheApp::new();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    let helm = ToolUse {
        tool: "helm",
        ..kubectl
    };
    let opt_ins = OptIns::stored_in(config.path());
    assert_eq!(
        opt_ins.allow_tool(&kubectl, then.clone(), 1_800_000_000),
        ToolAllow::Kept
    );
    assert_eq!(
        opt_ins.allow_tool(&helm, then.clone(), 1_800_000_100),
        ToolAllow::Kept
    );

    crate::secrets::seal::set_foreign_for_this_test(true);
    assert!(crate::sandbox::local::renew_seal_key().expect("a new key"));
    // The person allows kubectl again: the set's first write since the new key.
    assert_eq!(
        opt_ins.allow_tool(&kubectl, then.clone(), 1_800_000_200),
        ToolAllow::Kept
    );

    let opt_ins = after_a_restart(config.path());
    assert_eq!(
        opt_ins.tool_standing(&kubectl, &then),
        ToolStanding::Allowed { at: 1_800_000_200 }
    );
    assert_eq!(
        opt_ins.tool_standing(&helm, &then),
        ToolStanding::Changed {
            at: 1_800_000_100,
            changed: vec![Thing::SealKey]
        },
        "the second Allow the key broke still says why after the write"
    );
    assert_eq!(
        opt_ins
            .tool_grants(project.path())
            .iter()
            .map(|one| one.tool.as_str())
            .collect::<Vec<_>>(),
        vec!["kubectl"],
        "what a new key broke is no Allow in the list"
    );

    assert!(
        !opt_ins
            .remove_tool(project.path(), "devops", "helm", "ci")
            .unwrap()
    );
    assert_eq!(
        after_a_restart(config.path()).tool_standing(&helm, &then),
        ToolStanding::Unasked,
        "a broken Allow the person kept off or removed asks with no reason"
    );
}

#[test]
fn in_the_app_after_a_new_keys_first_write_an_answer_put_back_is_never_said_to_be_the_keys() {
    let _app = InTheApp::new();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    let helm = ToolUse {
        tool: "helm",
        ..kubectl
    };
    let opt_ins = OptIns::stored_in(config.path());
    assert_eq!(
        opt_ins.allow_tool(&helm, then.clone(), 1_800_000_000),
        ToolAllow::Kept
    );
    let file = in_config(config.path());
    let copy = std::fs::read(&file).unwrap();
    assert!(
        opt_ins
            .remove_tool(project.path(), "devops", "helm", "ci")
            .unwrap()
    );

    crate::secrets::seal::set_foreign_for_this_test(true);
    assert!(crate::sandbox::local::renew_seal_key().expect("a new key"));
    assert_eq!(
        opt_ins.allow_tool(&kubectl, then.clone(), 1_800_000_100),
        ToolAllow::Kept
    );
    std::fs::write(&file, copy).unwrap();

    assert_eq!(
        after_a_restart(config.path()).tool_standing(&helm, &then),
        ToolStanding::Unasked,
        "a removed Allow put back from before is no Allow a new key broke"
    );
}

#[test]
fn in_the_app_a_tools_allow_that_stopped_holding_with_no_new_key_asks_again_with_no_reason() {
    let _app = InTheApp::new();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    assert_eq!(
        OptIns::stored_in(config.path()).allow_tool(&kubectl, then.clone(), 1),
        ToolAllow::Kept
    );

    crate::secrets::seal::set_for_this_test(Some(vec![9; 32]));

    assert_eq!(
        OptIns::stored_in(config.path()).tool_standing(&kubectl, &then),
        ToolStanding::Unasked,
        "a key that changed by no press of purlis's is not vouched for"
    );
}

#[test]
fn in_the_app_an_edited_or_unsealed_answer_asks_again() {
    let _app = InTheApp::new();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    let opt_ins = OptIns::stored_in(config.path());
    assert_eq!(
        opt_ins.allow_tool(&kubectl, then.clone(), 1),
        ToolAllow::Kept
    );
    opt_ins.allow("devops", "id-shop", "shop", then.clone());
    assert_eq!(
        opt_ins.tool_standing(&kubectl, &then),
        ToolStanding::Allowed { at: 1 }
    );

    let file = in_config(config.path());
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("devops", "intern")).unwrap();

    let intern = ToolUse {
        persona: "intern",
        ..kubectl
    };
    assert_eq!(opt_ins.tool_standing(&intern, &then), ToolStanding::Unasked);
    assert_eq!(
        opt_ins.standing("intern", "id-shop", &then),
        Standing::Unasked
    );

    // And a later write of the app's never seals what it found.
    opt_ins.allow("steward", "id-bank", "bank", then.clone());
    assert_eq!(opt_ins.tool_standing(&intern, &then), ToolStanding::Unasked);
    assert_eq!(
        opt_ins.standing("intern", "id-shop", &then),
        Standing::Unasked
    );
}

#[test]
fn in_the_app_a_removed_answer_put_back_from_a_copy_asks_again() {
    let _app = InTheApp::new();
    let config = tempfile::tempdir().unwrap();
    let then = bound("ci", "d1", "i1");
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("devops", "id-shop", "shop", then.clone());
    let file = in_config(config.path());
    let copy = std::fs::read(&file).unwrap();
    assert!(opt_ins.remove("devops", "id-shop", "ci").unwrap());

    std::fs::write(&file, copy).unwrap();

    assert_eq!(
        after_a_restart(config.path()).standing("devops", "id-shop", &then),
        Standing::Unasked
    );
}

#[test]
fn the_unsealed_opt_ins_of_before_are_removed_and_asked_again() {
    let config = tempfile::tempdir().unwrap();
    let then = bound("ci", "d1", "i1");
    let old = serde_json::json!([{
        "nonce": "01JB0NONCE0000000000000000",
        "persona": "devops",
        "login": "id-shop",
        "bound": then,
    }]);
    for name in OLD_IN_CONFIG {
        std::fs::write(config.path().join(name), old.to_string()).unwrap();
    }

    let opt_ins = OptIns::stored_in(config.path());

    assert_eq!(
        opt_ins.standing("devops", "id-shop", &then),
        Standing::Unasked
    );
    for name in OLD_IN_CONFIG {
        assert!(!config.path().join(name).exists(), "{name}");
    }
}

#[test]
fn an_answer_for_a_pool_that_is_gone_no_longer_holds() {
    let config = tempfile::tempdir().unwrap();

    assert_eq!(
        pool_no_longer_holds_with(
            Ok("/var/run/docker.sock".into()),
            config.path(),
            &bound("builds", "d1", "i1")
        )
        .as_deref(),
        Some("the pool is not on this machine any more")
    );
}

#[test]
fn a_change_to_any_field_of_what_a_tool_was_allowed_for_asks_again() {
    let project = tempfile::tempdir().unwrap();
    let then = bound("ci", "d1", "i1");
    let kubectl = used(project.path(), "cluster", "digest-1");
    let opt_ins = OptIns::default();
    assert_eq!(
        opt_ins.allow_tool(&kubectl, then.clone(), 7),
        ToolAllow::ForThisRun,
        "nowhere to keep it: held for this run"
    );
    // Named one by one, with no `..`: a field added to `Bound` fails to compile here.
    let Bound {
        pool: _,
        definition,
        image,
        runner,
        runner_key,
        runner_image,
        pod,
        engine,
        marked,
    } = then.clone();
    let other = |was: &str| format!("{was}x");

    for now in [
        Bound {
            definition: other(&definition),
            ..then.clone()
        },
        Bound {
            image: other(&image),
            ..then.clone()
        },
        Bound {
            runner: other(&runner),
            ..then.clone()
        },
        Bound {
            runner_key: other(&runner_key),
            ..then.clone()
        },
        Bound {
            runner_image: other(&runner_image),
            ..then.clone()
        },
        Bound {
            pod: other(&pod),
            ..then.clone()
        },
        Bound {
            engine: other(&engine),
            ..then.clone()
        },
        Bound {
            marked: !marked,
            ..then.clone()
        },
    ] {
        assert!(
            matches!(
                opt_ins.tool_standing(&kubectl, &now),
                ToolStanding::Changed { ref changed, .. } if !changed.is_empty()
            ),
            "{now:?}"
        );
    }
}

#[test]
fn in_the_app_an_answer_copied_to_another_config_folder_asks_again() {
    let _app = InTheApp::new();
    let (config, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let then = bound("ci", "d1", "i1");
    OptIns::stored_in(config.path()).allow("devops", "id-shop", "shop", then.clone());
    OptIns::stored_in(other.path()).allow("devops", "id-bank", "bank", then.clone());
    assert_eq!(
        after_a_restart(config.path()).standing("devops", "id-shop", &then),
        Standing::Allowed,
        "another folder's write leaves this one's anchor alone"
    );

    std::fs::copy(in_config(config.path()), in_config(other.path())).unwrap();

    assert_eq!(
        after_a_restart(other.path()).standing("devops", "id-shop", &then),
        Standing::Unasked
    );
}

#[test]
fn in_the_app_a_logins_answer_relabelled_as_a_tools_counts_as_neither() {
    let _app = InTheApp::new();
    let config = tempfile::tempdir().unwrap();
    let then = bound("ci", "d1", "i1");
    OptIns::stored_in(config.path()).allow("devops", "id-shop", "shop", then.clone());
    let file = in_config(config.path());
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("\"login\"", "\"tool\"")).unwrap();

    let restarted = after_a_restart(config.path());

    assert_eq!(
        restarted.standing("devops", "id-shop", &then),
        Standing::Unasked
    );
    assert!(restarted.tool_grants(Path::new("")).is_empty());
}

#[test]
fn in_the_app_a_removal_neither_file_nor_keyring_could_take_is_said_to_hold_for_this_run() {
    let _app = InTheApp::new();
    let config = tempfile::tempdir().unwrap();
    let then = bound("builds", "d1", "i1");
    let opt_ins = OptIns::stored_in(config.path());
    opt_ins.allow("steward", "id-shop", "shop", then.clone());
    let other = held_by_another_process(config.path());
    crate::secrets::seal::set_keep_fails_for_this_test(Some("the keyring is locked"));

    let busy = opt_ins.remove_within(
        std::time::Duration::from_millis(60),
        "steward",
        "id-shop",
        "builds",
    );

    crate::secrets::seal::set_keep_fails_for_this_test(None);
    assert!(!busy.unwrap_err().lasting);
    drop(other);
    assert_eq!(
        opt_ins.standing("steward", "id-shop", &then),
        Standing::Unasked,
        "it no longer applies in this run"
    );
}

/// **A native SSH host is sent a value as the person's own Docker pool is** (#10267): to the purlis
/// paired there, by its key, and never once a chat ran there without the sandbox. This machine's
/// own Docker plays no part.
#[test]
fn a_native_ssh_host_is_sent_a_value_until_a_chat_runs_there_without_the_sandbox() {
    use crate::runners::sshhost::{self, tests as hosts};
    let config = tempfile::tempdir().unwrap();
    let (pool, kept) = (hosts::a_pool("box"), hosts::a_runner("box"));
    sshhost::keep_host_locked(
        config.path(),
        &pool,
        &kept,
        &hosts::a_desktop(),
        &crate::runners::lock(config.path()),
    )
    .unwrap();
    let sent = |reached: Option<&str>| {
        Bound::over_the_link_with_kinded(Err("no Docker".into()), config.path(), "box", reached)
    };
    let bound = sent(Some(&kept.reached())).unwrap();
    assert!(!bound.on_a_cluster());
    assert_eq!(sent(None).unwrap(), bound);
    let another = hosts::a_runner("box").reached();
    assert!(matches!(sent(Some(&another)), Err(NotSent::NotYours(_))));

    crate::runnertaint::mark_pool(
        config.path(),
        "box",
        &crate::runnertaint::Marked::now(crate::runnertaint::Cause::Ran, None),
    )
    .unwrap();

    assert!(matches!(
        sent(Some(&kept.reached())),
        Err(NotSent::NotYours(_))
    ));
}
