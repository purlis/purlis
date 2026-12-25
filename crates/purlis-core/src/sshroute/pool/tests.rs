// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// **Two links' `docker`s, each pointed at its pool's forward, never share what their pins
/// said** (#7922): [`pointed`], which every [`docker_of`] result is made with, gives each its
/// own slot, even from a `docker` that already keeps one, so one link's pin check never hands
/// its `docker info` to another link's daemon check.
/// Seen red: with `keeping_what_its_pin_said` keeping a slot it was handed, the second link's
/// check took the first's options and ran no `docker info` of its own.
#[test]
fn two_links_pointed_at_a_forward_never_share_what_their_pins_said() {
    use crate::dockerpool::tests::{FakeDocker, info_of, inspected, made, runs_of};
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        &info_of(
            "PINNED",
            &serde_json::json!(["name=seccomp,profile=builtin"]),
        ),
    );
    let remote = Remote {
        route: crate::sshroute::Route::parse("ssh://me@box").unwrap(),
        pin: crate::sshroute::Pin {
            host_key: crate::sshroute::HostKey::parse(
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
            )
            .unwrap(),
            engine: crate::sshroute::EnginePin::Docker("PINNED".into()),
        },
    };
    let here = tempfile::tempdir().unwrap();
    let link = |docker: &Docker| {
        pointed(
            docker,
            Path::new("/usr/bin/ssh"),
            "far",
            &remote,
            here.path().join("forward.sock"),
            here.path(),
        )
        .unwrap()
    };
    // Already keeping: the slot it holds is never handed to a link.
    let base = fake
        .docker()
        .with_pin_clock_stopped_at(std::time::Instant::now())
        .keeping_what_its_pin_said();
    let first = link(&base);
    let second = link(&base);
    assert_eq!(
        connect::engine_holds(&first, &remote.route, &remote.pin),
        Ok(())
    );
    let read = runs_of(&fake, "info ");
    // The second link's check reads the daemon itself, here as the whole info it can't pass.
    assert!(second.check(&made()).is_err(), "{}", fake.file("log"));
    assert!(runs_of(&fake, "info ") > read, "{}", fake.file("log"));
    assert!(base.check(&made()).is_err(), "{}", fake.file("log"));
    // The first link's is still its own.
    let read = runs_of(&fake, "info ");
    assert!(first.check(&made()).is_ok(), "{}", fake.file("log"));
    assert_eq!(runs_of(&fake, "info "), read, "{}", fake.file("log"));
}

fn silent() -> Finding {
    Finding::EngineSilent {
        host: "box".to_owned(),
        said: "no".to_owned(),
    }
}

/// **A config that cannot be read is Refused with its reason, not Unreachable** (#7187,
/// steward decision 2026-11-19): waiting does not mend a runners file that is not as purlis
/// writes it, so the link stops, says why and offers Check pool.
#[cfg(unix)]
#[test]
fn a_config_that_cannot_be_read_is_refused_with_its_reason() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    let folder = crate::machine::dir(config.path());
    std::fs::create_dir_all(&folder).unwrap();
    // A file others may read is refused as unsafe, whatever it holds.
    let file = folder.join(crate::machine::RUNNERS_FILE);
    std::fs::write(&file, "{}").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let local = Docker::at("/usr/local/bin/docker");
    let (said, state) =
        docker_of_named_in_state(config.path(), &local, "box").expect_err("unreadable");
    assert_eq!(state, connect::RemoteState::Refused, "{said}");
    assert!(said.contains("could not be read safely"), "{said}");
}

#[test]
fn a_failing_forward_waits_twice_as_long_each_time_up_to_a_cap() {
    assert_eq!(retry_after(1), RETRY_FIRST);
    assert_eq!(retry_after(2), RETRY_FIRST * 2);
    assert_eq!(retry_after(3), RETRY_FIRST * 4);
    assert_eq!(retry_after(30), RETRY_MOST);
    assert_eq!(retry_after(u32::MAX), RETRY_MOST);
}

#[test]
fn within_its_wait_a_failing_forward_is_answered_with_what_was_found_and_nothing_is_contacted() {
    let now = Instant::now();
    let failing = Failing::first(silent(), now);
    assert_eq!(failing.ask(now), Ask::Answer(silent()));
    assert_eq!(
        failing.ask(now + RETRY_FIRST - Duration::from_millis(1)),
        Ask::Answer(silent())
    );
    assert_eq!(failing.ask(now + RETRY_FIRST), Ask::Try);
}

#[test]
fn try_now_forgets_the_pools_remembered_failure_and_leaves_other_pools_waiting() {
    let remote = crate::runners::tests::remote_on("try-now");
    let now = Instant::now();
    note_failing("try-now-a", &remote, Failing::first(silent(), now));
    note_failing("try-now-b", &remote, Failing::first(silent(), now));
    let waiting = failing("try-now-a", &remote).unwrap();
    assert_eq!(waiting.ask(now), Ask::Answer(silent()), "it is waiting");
    let began = Instant::now();
    try_now("try-now-a");
    assert!(
        cleared_since("try-now-a", began),
        "a try begun before the click is not kept"
    );
    assert!(!cleared_since("try-now-b", began));
    assert_eq!(
        failing("try-now-a", &remote),
        None,
        "the click dials at once"
    );
    assert!(
        failing("try-now-b", &remote).is_some(),
        "another pool keeps its wait"
    );
    forget_failing("try-now-b");
}

#[test]
fn a_pools_try_now_mark_goes_when_the_pool_is_gone() {
    let marked = |pool: &str| {
        CLEARED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(pool)
    };
    try_now("prune-gone");
    try_now("prune-kept");
    assert!(marked("prune-gone"));
    pool_gone("prune-gone");
    assert!(!marked("prune-gone"), "a pool that is gone needs no mark");
    assert!(marked("prune-kept"), "another pool keeps its mark");
    pool_gone("prune-kept");
}

#[test]
fn a_try_that_fails_again_waits_longer_and_keeps_why_for_minutes() {
    let now = Instant::now();
    let failing = Failing::first(silent(), now);
    let later = now + RETRY_FIRST;
    assert!(
        !failing.looks_again(later),
        "why is kept, not looked at again"
    );
    let again = failing.failed_again(later, None);
    assert_eq!(again.failures, 2);
    assert_eq!(again.finding, silent());
    assert_eq!(again.found_at, now);
    assert_eq!(again.next_try, later + RETRY_FIRST * 2);
    assert_eq!(again.ask(later + RETRY_FIRST), Ask::Answer(silent()));
    // Past the minutes why is kept for, a failed try is looked at again, and what it finds
    // is kept from then.
    let much_later = now + FINDING_KEPT_FOR;
    assert!(again.looks_again(much_later));
    let refused = Finding::SignInRefused {
        host: "box".to_owned(),
    };
    let looked = again.failed_again(much_later, Some(refused.clone()));
    assert_eq!(looked.finding, refused);
    assert_eq!(looked.found_at, much_later);
    assert_eq!(looked.failures, 3);
}
/// **A link to a runner of a pool on another machine is refused where its `docker` can't be
/// pointed there**, over SSH to a Docker or to a Podman alike: never made with this machine's.
#[test]
fn a_link_to_a_pool_on_another_machine_never_falls_back_to_this_machines_docker() {
    use crate::runners::{Pool, Set, record_pool};
    let image = crate::dockerpool::Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "0".repeat(64)
    ))
    .unwrap();
    let host_key = crate::sshroute::HostKey::parse(
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
    )
    .unwrap();
    // Settings this deep leave no room for the forward's socket beside them.
    let config = tempfile::tempdir().unwrap();
    let deep = config.path().join("d".repeat(120)).join("docker-settings");
    let local = Docker::at("/usr/local/bin/docker").with_settings_in(&deep);
    for (name, engine) in [
        (
            "on-docker",
            crate::sshroute::EnginePin::Docker("ABCD:EFGH:IJKL".to_owned()),
        ),
        (
            "on-podman",
            crate::sshroute::EnginePin::Podman {
                socket: "/run/podman/podman.sock".to_owned(),
                graph_root: "/var/lib/containers/storage".to_owned(),
            },
        ),
    ] {
        let remote = crate::runners::Remote {
            route: crate::sshroute::Route::parse("ssh://me@build-box/var/run/docker.sock").unwrap(),
            pin: crate::sshroute::Pin {
                host_key: host_key.clone(),
                engine,
            },
        };
        let pool = Pool::new(name, image.clone(), Set::default())
            .unwrap()
            .on(Some(remote));
        record_pool(config.path(), &pool).unwrap();
        assert!(is_remote(config.path(), name));
        let linked = docker_for_kept_link(config.path(), &local, name);
        assert!(linked.is_err(), "{name}: linked with {linked:?}");
    }
    // Over Docker's TLS API the link's docker is pointed at the pool's route, never here.
    let tls = crate::tlsroute::Remote {
        route: crate::tlsroute::Route::parse("tcp://build-box").unwrap(),
        files: crate::tlsroute::Files::new(
            "/home/me/.docker/ca.pem".into(),
            "/home/me/.docker/cert.pem".into(),
            crate::tlsroute::KeyFrom::File("/home/me/.docker/key.pem".into()),
        )
        .unwrap(),
        pin: crate::tlsroute::Pin {
            ca: crate::tlsroute::Fingerprint::of_der(b"ca"),
            engine: "ABCD:EFGH:IJKL".to_owned(),
        },
    };
    let pool = Pool::new("on-tls", image.clone(), Set::default())
        .unwrap()
        .on_engine(Some(crate::runners::RemoteEngine::Tls(tls.clone())));
    record_pool(config.path(), &pool).unwrap();
    let linked = docker_for_kept_link(config.path(), &local, "on-tls").unwrap();
    assert_eq!(
        linked.over_tls_to(),
        Some(&crate::tlsroute::Through::of(&tls))
    );
    // A pool on this machine is linked with this machine's docker, as before.
    record_pool(
        config.path(),
        &Pool::new("here", image, Set::default()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        docker_for_kept_link(config.path(), &local, "here"),
        Ok(local)
    );
}

/// **A record of pools that can't be read refuses the link**: it may name a pool on another
/// machine, so this machine's docker is never taken for it.
#[test]
fn a_link_is_refused_where_the_pools_cant_be_read() {
    let config = tempfile::tempdir().unwrap();
    let file = crate::machine::dir(config.path()).join(crate::machine::RUNNERS_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // Readable by others, so purlis won't read it.
    std::fs::write(&file, r#"{"version":1,"pools":[],"runners":[]}"#).unwrap();
    assert!(crate::runners::pools(config.path()).is_err());
    let local = Docker::at("/usr/local/bin/docker");
    let linked = docker_for_kept_link(config.path(), &local, "build-box");
    assert!(linked.is_err(), "linked with {linked:?}");
}

#[test]
fn a_forward_held_from_before_that_went_silent_is_opened_once_again_before_it_refuses() {
    // Its machine restarted: ssh ran on and its socket stayed, and nothing crossed.
    let check = |through: &u32| if *through == 1 { Err(silent()) } else { Ok(()) };
    let mut opened = 0;
    let through = checked_or_opened_again(1, false, &check, &mut || {
        opened += 1;
        Ok(Some(2))
    });
    assert_eq!(
        through,
        Through {
            docker: 2,
            opened: true,
            checked: Ok(())
        }
    );
    assert_eq!(opened, 1, "opened again once");

    // Silent again through the new one: said, with nothing more opened.
    let mut opened = 0;
    let through = checked_or_opened_again(1, false, &|_: &u32| Err(silent()), &mut || {
        opened += 1;
        Ok(Some(2))
    });
    assert_eq!((through.opened, through.checked), (true, Err(silent())));
    assert_eq!(opened, 1);
}

#[test]
fn a_forward_whose_ssh_runs_on_is_kept_for_its_links_when_the_engine_is_only_slow() {
    let through = checked_or_opened_again(1, false, &|_: &u32| Err(silent()), &mut || Ok(None));
    assert_eq!(
        through,
        Through {
            docker: 1,
            opened: false,
            checked: Err(silent())
        }
    );
}

#[test]
fn a_forward_just_opened_or_an_engine_not_the_pinned_one_is_never_opened_again() {
    let mut opened = 0;
    let through = checked_or_opened_again(1, true, &|_: &u32| Err(silent()), &mut || {
        opened += 1;
        Ok(Some(2))
    });
    assert_eq!(through.checked, Err(silent()));
    let changed = Finding::Here("another engine".to_owned());
    let through = checked_or_opened_again(1, false, &|_: &u32| Err(changed.clone()), &mut || {
        opened += 1;
        Ok(Some(2))
    });
    assert_eq!(through.checked, Err(changed));
    assert_eq!(opened, 0);
}

/// **A warm that fails holds back no start** (#7866): a pool whose machine does not answer as
/// its project opens keeps no failing forward, so the start after it tries the machine afresh;
/// the start's own failure is kept as before.
#[cfg(unix)]
#[test]
fn a_warm_that_fails_leaves_the_next_start_to_try_its_machine_afresh() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join("ssh");
    std::fs::write(&ssh, "#!/bin/sh\nexit 255\n").unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (links, settings) = (dir.path().join("l"), dir.path().join("s"));
    let remote = crate::runners::tests::remote_on("asleep");
    let image = crate::dockerpool::Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "4f".repeat(32)
    ))
    .unwrap();
    let pool = crate::runners::Pool::new("warm-asleep", image, crate::runners::Set::default())
        .unwrap()
        .on(Some(remote.clone()));
    let fake = crate::dockerpool::tests::FakeDocker::new(&crate::dockerpool::tests::inspected());
    let docker = fake.docker();

    assert!(warm_through(&docker, &ssh, &pool, &links, &settings).is_err());
    assert_eq!(failing("warm-asleep", &remote), None);

    assert!(docker_through(&docker, &ssh, "warm-asleep", &remote, &links, &settings).is_err());
    assert!(
        failing("warm-asleep", &remote).is_some(),
        "a start's failure still waits before its machine is tried again"
    );
    forget_failing("warm-asleep");
}

/// **A pin checked over a forward is taken for as long as that forward is held, and no longer**
/// (#7866, the steward's ruling on #7186's Q5): a start long after a warm runs no
/// `engine_pin_check` again, while a forward dropped and opened again, or a pin changed, is
/// checked anew.
/// Seen red: with the 30 s the check was kept for, one made 31 minutes before over the forward
/// still held was not taken.
#[test]
fn a_pin_checked_over_a_forward_is_taken_while_that_forward_is_held_however_long_ago() {
    let pin = crate::runners::tests::remote_on("held").pin;
    let kept = (pin.clone(), 7);
    assert!(
        still_checked(Some(&kept), &pin, Some(7)),
        "the forward it was checked over"
    );
    assert!(
        !still_checked(Some(&kept), &pin, Some(8)),
        "a forward opened again"
    );
    assert!(
        !still_checked(Some(&kept), &pin, None),
        "a forward dropped or let go of"
    );
    assert!(
        !still_checked(None, &pin, Some(7)),
        "never checked, or forgotten"
    );
    let moved = crate::sshroute::Pin {
        engine: crate::sshroute::EnginePin::Docker("ANOTHER:ENGINE".to_owned()),
        ..pin.clone()
    };
    assert!(
        !still_checked(Some(&kept), &moved, Some(7)),
        "the pool's pin changed"
    );
}

/// **Check again in Pool setup checks every engine again** (#7866): a check kept for the life of
/// its forward is forgotten when the person asks ([`look_again`] calls it).
#[test]
fn check_again_forgets_every_engine_checked_over_ssh() {
    let pin = crate::runners::tests::remote_on("held").pin;
    CHECKED
        .lock()
        .unwrap()
        .insert("checked-before".to_owned(), (pin, 7));
    forget_every_check();
    assert!(!CHECKED.lock().unwrap().contains_key("checked-before"));
}

/// **A warm leaves an earlier start's back-off as it found it** (#7866): a start that failed is
/// waiting before its machine is tried again, and a project opening meanwhile neither clears that
/// wait nor adds one of its own.
/// Seen red: the warm's failure forgot the failing forward the start had left.
#[cfg(unix)]
#[test]
fn a_warm_leaves_the_back_off_an_earlier_start_left() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join("ssh");
    std::fs::write(&ssh, "#!/bin/sh\nexit 255\n").unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (links, settings) = (dir.path().join("l"), dir.path().join("s"));
    let remote = crate::runners::tests::remote_on("backing-off");
    let image = crate::dockerpool::Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "4f".repeat(32)
    ))
    .unwrap();
    let pool = crate::runners::Pool::new("warm-backing-off", image, crate::runners::Set::default())
        .unwrap()
        .on(Some(remote.clone()));
    let docker =
        crate::dockerpool::tests::FakeDocker::new(&crate::dockerpool::tests::inspected()).docker();

    let started = Failing::first(silent(), Instant::now());
    note_failing("warm-backing-off", &remote, started.clone());
    assert!(warm_through(&docker, &ssh, &pool, &links, &settings).is_err());
    assert_eq!(
        failing("warm-backing-off", &remote),
        Some(started),
        "the start's wait is the start's"
    );
    forget_failing("warm-backing-off");
}

/// **A start that fails while a warm runs keeps its back-off** (#7866): the warm writes no
/// failing forward at all, so it can put back none over what a start found meanwhile.
/// Seen red: the warm, ending after the start, put back the nothing it had found before it.
#[cfg(unix)]
#[test]
fn a_start_that_fails_while_a_warm_runs_keeps_its_back_off() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join("ssh");
    // Slow to fail, so the start's failure lands while the warm still runs.
    std::fs::write(&ssh, "#!/bin/sh\nsleep 1\nexit 255\n").unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (links, settings) = (dir.path().join("l"), dir.path().join("s"));
    let remote = crate::runners::tests::remote_on("racing");
    let image = crate::dockerpool::Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "4f".repeat(32)
    ))
    .unwrap();
    let pool = crate::runners::Pool::new("warm-racing", image, crate::runners::Set::default())
        .unwrap()
        .on(Some(remote.clone()));
    let docker =
        crate::dockerpool::tests::FakeDocker::new(&crate::dockerpool::tests::inspected()).docker();

    let warming = std::thread::spawn({
        let (docker, ssh, pool) = (docker.clone(), ssh.clone(), pool.clone());
        let (links, settings) = (links.clone(), settings.clone());
        move || warm_through(&docker, &ssh, &pool, &links, &settings)
    });
    std::thread::sleep(Duration::from_millis(300));
    let started = Failing::first(silent(), Instant::now());
    note_failing("warm-racing", &remote, started.clone());
    assert!(warming.join().unwrap().is_err());

    assert_eq!(
        failing("warm-racing", &remote),
        Some(started),
        "the start's failure, found while the warm ran, is kept"
    );
    forget_failing("warm-racing");
}

/// A start's failing forward found a minute ago, so its wait is over and the next ask tries.
fn waited_out() -> Failing {
    Failing::first(silent(), Instant::now() - Duration::from_secs(60))
}

/// **A warm after a start's wait is over that opens the forward, and finds the server refuses
/// to forward, clears the start's back-off and keeps none of its own** (#7866, ADR 0078 as
/// amended 2026-11-29 §2): it reached the machine, as any reach that opens the forward does, so
/// the start's wait goes; what it found is the warm's, so none is kept, and the next start tries
/// the machine afresh and keeps what it finds.
#[cfg(unix)]
#[test]
fn a_warm_that_opens_the_forward_and_is_refused_it_clears_a_waited_out_back_off_and_keeps_none() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join("ssh");
    let exe = std::env::current_exe().unwrap();
    // A forward that opens (the forward tests' own stand-in), a channel the server refuses
    // (`-W`, 255), and a sign-in and a probe that find the socket there (0).
    std::fs::write(
        &ssh,
        format!(
            "#!/bin/sh\nforwarding=\n\
             for a in \"$@\"; do [ \"$a\" = -W ] && exit 255; done\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in\n\
                 -G) printf 'hostname box\\nuser me\\n'; exit 0;;\n\
                 -L) forwarding=$2;;\n\
               esac\n\
               shift\n\
             done\n\
             [ -n \"$forwarding\" ] && PURLIS_TEST_SSH_FORWARDING=\"$forwarding\" exec '{}' \
             --exact sshroute::forward::tests::stands_in_for_ssh --ignored --quiet\n\
             exit 0\n",
            exe.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (links, settings) = (dir.path().join("l"), dir.path().join("s"));
    let remote = crate::runners::tests::remote_on("refusing");
    let image = crate::dockerpool::Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "4f".repeat(32)
    ))
    .unwrap();
    let pool = crate::runners::Pool::new("warm-refused", image, crate::runners::Set::default())
        .unwrap()
        .on(Some(remote.clone()));
    let fake = crate::dockerpool::tests::FakeDocker::new(&crate::dockerpool::tests::inspected());
    // Nothing comes back through the forward: the engine is silent over it.
    fake.set("info", "not an answer");

    note_failing("warm-refused", &remote, waited_out());
    let warmed = warm_through(&fake.docker(), &ssh, &pool, &links, &settings);
    forward::let_go("warm-refused");

    assert!(
        matches!(warmed, Err(Finding::ForwardingRefused { .. })),
        "{warmed:?}"
    );
    assert_eq!(
        failing("warm-refused", &remote),
        None,
        "the warm reached the machine: the start's wait goes, and the warm keeps none"
    );
}

/// **A warm after a start's wait is over that fails again leaves the start's back-off as it
/// was** (#7866): it is not made longer, and the next start, which tries since the wait is over,
/// keeps what it finds.
#[cfg(unix)]
#[test]
fn a_warm_that_tries_after_a_waited_out_back_off_and_fails_leaves_it_as_it_was() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join("ssh");
    std::fs::write(&ssh, "#!/bin/sh\nexit 255\n").unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (links, settings) = (dir.path().join("l"), dir.path().join("s"));
    let remote = crate::runners::tests::remote_on("still-asleep");
    let image = crate::dockerpool::Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "4f".repeat(32)
    ))
    .unwrap();
    let pool = crate::runners::Pool::new("warm-retried", image, crate::runners::Set::default())
        .unwrap()
        .on(Some(remote.clone()));
    let docker =
        crate::dockerpool::tests::FakeDocker::new(&crate::dockerpool::tests::inspected()).docker();

    let started = waited_out();
    note_failing("warm-retried", &remote, started.clone());
    assert!(warm_through(&docker, &ssh, &pool, &links, &settings).is_err());

    assert_eq!(
        failing("warm-retried", &remote),
        Some(started),
        "the start's back-off, as the start left it"
    );
    forget_failing("warm-retried");
}

/// **A pool reached at another address is tried there at once** (#10265): what failed at the
/// address it left says nothing of the new one, whose pin may be the same.
#[test]
fn a_forward_that_failed_at_the_address_a_pool_left_is_not_waited_for_at_its_new_one() {
    let was = crate::runners::tests::remote_on("left");
    let now = Remote {
        route: crate::runners::tests::remote_on("moved-to").route,
        pin: was.pin.clone(),
    };
    note_failing("moved-pool", &was, Failing::first(silent(), Instant::now()));
    assert!(failing("moved-pool", &was).is_some());
    assert_eq!(failing("moved-pool", &now), None);
    forget_failing("moved-pool");
}
