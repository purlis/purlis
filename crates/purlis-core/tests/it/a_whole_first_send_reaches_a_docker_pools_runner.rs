// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A whole first send to a Docker pool's runner on this machine, cell by cell** (#9340, B2 of
//! the code-to-runners effort, D9.3 and D9.4): the reproduction matrix of the send that failed
//! on 2026-12-09 with "the host closed the link", kept as tests.
//!
//! - purlis's own history, whole, to a fresh runner at the pool's default memory; a generated
//!   repository of [`GENERATED_MIB`] MiB to a fresh runner and then to its successor made beside
//!   it (a new container with a new home volume, as after a desktop update, #2749), at the
//!   default memory and at half of it: each is taken, and the runner's cgroup counts no
//!   out-of-memory kill;
//! - the runner's home, on the engine's disk, filled until too little is left for the send:
//!   refused `no_room` (D1, #9345), with the link up;
//! - the runner's container stopped mid-send: the link ends under the send, in the words of
//!   2026-12-09 (the pinning cell, which P2 turns over);
//! - the `docker exec` that carries the link killed mid-send: the link ends, the runner runs on;
//! - the link renewed ahead of its limit while a take runs: the take dies with the old link once
//!   the ping's deadline has passed.
//!
//! Each cell prints its row of the cause table (`support::first_send::row`) to the job's
//! summary. It needs Docker and a runner image of this build, named by digest in
//! `DOCKER_POOL_TEST_IMAGE`, as `code_crosses_to_a_docker_pools_runner_and_back` does; without
//! it a cell runs nothing and passes, except in the parity job (`PURLIS_PARITY`), where it fails.

#![cfg(unix)]

use std::time::Duration;

use purlis_core::dockerpool::{self, Docker, Image, Limits, Made, Runner};
use purlis_session_protocol::hostlink::{LinkKey, Liveness, Pinned};

use crate::support::first_send::{
    self, Bundle, Ended, Evidence, Fault, GENERATED_MIB, PROJECT, Removes, cli, send_whole,
};

/// The pool's default memory, and half of it (D9.4).
const DEFAULT_MEMORY: u64 = 4096;
const HALF_MEMORY: u64 = DEFAULT_MEMORY / 2;

/// What the disk cell leaves free on the runner's home: room for a runner's host and its
/// project, not for the send.
const ROOM_LEFT_MIB: u64 = 96;

/// The code a runner short of room refuses a send with (D1, #9345: `session::NO_ROOM`, which this
/// branch cannot name until main is merged in).
const NO_ROOM: &str = "no_room";

/// The file that fills it.
const FILLER: &str = ".b2-filler";

/// This machine's Docker and the runner image of this build, or `None` on a laptop without them.
fn engine() -> Option<(Docker, Image, tempfile::TempDir)> {
    let image = crate::support::real_infra::fixture_or_skip(
        "a runner image of this build on a local Docker",
        "DOCKER_POOL_TEST_IMAGE (tests/parity/build-images.sh)",
        std::env::var("DOCKER_POOL_TEST_IMAGE").ok(),
    )?;
    let settings = tempfile::tempdir().unwrap();
    let docker = Docker::at(std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()))
        .with_settings_in(settings.path().join("docker-settings"));
    first_send::heading();
    Some((
        docker,
        Image::pinned(&image).expect("the image is named by digest"),
        settings,
    ))
}

/// A pool's name for one cell.
fn pool() -> String {
    format!("b2-{}", ulid::Ulid::generate().to_string().to_lowercase())
}

/// A runner of `image` named `name`, limited to `memory_mib`, made and paired; what the desktop
/// pins of it.
fn made(
    docker: &Docker,
    image: &Image,
    name: &str,
    memory_mib: u64,
    home_volume: Option<String>,
    desktop: &Pinned,
    removes: &mut Removes,
) -> (Made, Pinned) {
    let (user, home) = docker.declared(image).expect("the image declares its user");
    let runner = Runner::new(name, image.clone(), user, &home)
        .unwrap()
        .limited(Limits::new(2000, memory_mib, 1024, 1024).unwrap())
        .named_as_kept(None, home_volume);
    let made = docker
        .make(&runner)
        .expect("the runner's container is made");
    removes.made.push(made.clone());
    let pinned = docker.pair(&made, desktop).expect("the runner is paired");
    (made, pinned)
}

/// One whole send of `bundle` to `made`'s runner, linked with `liveness`, `fault` put under it;
/// how it ended and what the runner says of itself after.
fn sent(
    docker: &Docker,
    made: &Made,
    key: &LinkKey,
    runner: Pinned,
    liveness: Liveness,
    bundle: &Bundle,
    fault: Option<Fault>,
) -> (Ended, Evidence) {
    let runtime = first_send::runtime();
    let ended = runtime.block_on(async {
        let (client, mut streams) = first_send::linked(docker, made, key, runner, liveness).await;
        client
            .hold_project(PROJECT, "")
            .await
            .expect("the runner holds the project");
        send_whole(&client, &mut streams, 1, bundle, fault).await
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
    (ended, Evidence::of(docker, made))
}

/// **A fresh runner, and then its successor made beside it where `successor` is, each take
/// `bundle` whole** at `memory_mib`, with no out-of-memory kill in either's cgroup.
fn sent_whole_to(
    docker: &Docker,
    image: &Image,
    bundle: &Bundle,
    memory_mib: u64,
    successor: bool,
) {
    let mut removes = Removes::new(docker);
    let (key, desktop) = first_send::desktop_key();
    let pool = pool();
    let cell = format!("whole first send, memory {memory_mib} MiB");
    let runners = [
        ("fresh", pool.clone()),
        ("successor", dockerpool::successor_name(&pool, image)),
    ];
    for (kind, name) in runners.into_iter().take(if successor { 2 } else { 1 }) {
        let (made, runner) = made(
            docker,
            image,
            &name,
            memory_mib,
            None,
            &desktop,
            &mut removes,
        );
        let (ended, seen) = sent(
            docker,
            &made,
            &key,
            runner,
            Liveness::default(),
            bundle,
            None,
        );
        first_send::row("local Docker", &cell, kind, bundle, &ended, &seen);
        assert!(
            ended.answer.is_ok(),
            "the {kind} runner at {memory_mib} MiB did not take {}: {}",
            bundle.named,
            ended.said()
        );
        assert!(
            seen.took(ended.transfer),
            "its host said it took the transfer: {:?}",
            seen.transfer_lines
        );
        assert_eq!(
            seen.oom_kills,
            Some(0),
            "no process of the {kind} runner was killed for memory"
        );
    }
}

/// **purlis's own history, whole, to a fresh runner at the default memory**: what 2026-12-09
/// sent. Once, and to a fresh runner only: the history was 2.7 GiB that day, most of it the
/// stories' screenshot baselines, and a send of it takes most of half an hour on a CI runner. A
/// successor and half the memory are the generated repository's cells, of about the size the
/// history was when the send was designed (235 MiB).
#[test]
fn purlis_history_reaches_a_fresh_runner_at_the_default_memory() {
    purlis_core::unsteered!();
    let Some((docker, image, _settings)) = engine() else {
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::purlis_history(scratch.path());
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    sent_whole_to(&docker, &image, &bundle, DEFAULT_MEMORY, false);
}

#[test]
fn a_generated_repository_reaches_a_fresh_runner_and_its_successor_at_the_default_memory() {
    purlis_core::unsteered!();
    let Some((docker, image, _settings)) = engine() else {
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    sent_whole_to(&docker, &image, &bundle, DEFAULT_MEMORY, true);
}

#[test]
fn a_generated_repository_reaches_a_fresh_runner_and_its_successor_at_half_the_memory() {
    purlis_core::unsteered!();
    let Some((docker, image, _settings)) = engine() else {
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    sent_whole_to(&docker, &image, &bundle, HALF_MEMORY, true);
}

/// **Docker's disk full** (D9.3's second cause): the runner's home, on the engine's disk, is
/// filled until [`ROOM_LEFT_MIB`] is left, less than the send. The runner refuses it `no_room`, its
/// typed refusal (D1, #9345), read by its code and never from its words; the link stays up; nothing is taken. The filler goes as soon as the send
/// ends, and the home with the runner. A volume made beforehand of a bounded size is no way in: a
/// runner's home is a volume made for it alone, and `Docker::make` refuses one already there.
#[test]
fn a_runner_home_too_small_for_the_send_refuses_it_as_a_full_disk_and_the_link_stays_up() {
    purlis_core::unsteered!();
    let Some((docker, image, _settings)) = engine() else {
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    let mut removes = Removes::new(&docker);
    let (key, desktop) = first_send::desktop_key();
    let (made, runner) = made(
        &docker,
        &image,
        &pool(),
        DEFAULT_MEMORY,
        None,
        &desktop,
        &mut removes,
    );
    let id = made.container.as_str();
    let left = cli(
        &docker,
        &[
            "exec",
            id,
            "sh",
            "-c",
            &format!(
                "set -e; free=$(df -Pk \"$HOME\" | awk 'NR==2 {{print $4}}'); \
                 fallocate -l $(( (free - {ROOM_LEFT_MIB} * 1024) * 1024 )) \"$HOME/{FILLER}\"; \
                 df -Pk \"$HOME\" | awk 'NR==2 {{print $4}}'"
            ),
        ],
    )
    .expect("the runner's home is filled");
    let left_mib = left.trim().parse::<u64>().unwrap_or(u64::MAX) / 1024;
    assert!(
        left_mib < bundle.bytes / (1024 * 1024),
        "the runner's home has less room than the send: {left_mib} MiB left for {}",
        bundle.named
    );
    let (ended, seen) = sent(
        &docker,
        &made,
        &key,
        runner,
        Liveness::default(),
        &bundle,
        None,
    );
    let _ = cli(
        &docker,
        &["exec", id, "sh", "-c", &format!("rm -f \"$HOME/{FILLER}\"")],
    );
    first_send::row(
        "local Docker",
        &format!("runner home with {ROOM_LEFT_MIB} MiB left"),
        "fresh",
        &bundle,
        &ended,
        &seen,
    );
    let refusal = ended
        .answer
        .as_ref()
        .err()
        .and_then(|error| error.refusal())
        .unwrap_or_else(|| panic!("the send was not refused: {}", ended.said()));
    assert_eq!(
        refusal.code,
        NO_ROOM,
        "the refusal is `no_room`: {}",
        ended.said()
    );
    assert!(seen.running, "the runner runs on");
}

/// **The runner's container stopped mid-send** (D9.3's third cause), as a suspend or a version
/// follow stops it: the link ends under the send with the words 2026-12-09 showed, "the host
/// closed the link". **This cell pins today's failure** (D9.4, r3 B8): P2 turns it over.
#[test]
fn a_runner_stopped_mid_send_ends_the_link_under_it_as_on_2026_12_09() {
    purlis_core::unsteered!();
    let Some((docker, image, _settings)) = engine() else {
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    let mut removes = Removes::new(&docker);
    let (key, desktop) = first_send::desktop_key();
    let (made, runner) = made(
        &docker,
        &image,
        &pool(),
        DEFAULT_MEMORY,
        None,
        &desktop,
        &mut removes,
    );
    let stop = Fault {
        at: bundle.bytes / 2,
        put: Box::new({
            let (docker, id) = (docker.clone(), made.container.as_str().to_owned());
            move || {
                let _ = cli(&docker, &["stop", &id]);
            }
        }),
    };
    let (ended, seen) = sent(
        &docker,
        &made,
        &key,
        runner,
        Liveness::default(),
        &bundle,
        Some(stop),
    );
    first_send::row(
        "local Docker",
        "container stopped mid-send",
        "fresh",
        &bundle,
        &ended,
        &seen,
    );
    assert_eq!(
        ended.said(),
        "the link ended before the host answered: the host closed the link",
        "the window is told what it was on 2026-12-09"
    );
    assert!(!seen.running, "the container stopped");
    assert!(!seen.oom_killed, "and not for memory");
}

/// **The `docker exec` that carries the link killed mid-send** (D9.3's fourth cause, on this
/// machine; the SSH forward's own cut is the remote matrix's): the link ends under the send, and
/// the runner's container runs on.
#[test]
fn a_docker_exec_killed_mid_send_ends_the_link_and_the_runner_runs_on() {
    purlis_core::unsteered!();
    let Some((docker, image, _settings)) = engine() else {
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    let mut removes = Removes::new(&docker);
    let (key, desktop) = first_send::desktop_key();
    let (made, runner) = made(
        &docker,
        &image,
        &pool(),
        DEFAULT_MEMORY,
        None,
        &desktop,
        &mut removes,
    );
    let cut = Fault {
        at: bundle.bytes / 2,
        put: Box::new({
            let pattern = format!("{} .*bridge$", made.container.as_str());
            move || {
                let _ = purlis_core::forklock::output(
                    std::process::Command::new("pkill").args(["-KILL", "-f", &pattern]),
                );
            }
        }),
    };
    let (ended, seen) = sent(
        &docker,
        &made,
        &key,
        runner,
        Liveness::default(),
        &bundle,
        Some(cut),
    );
    first_send::row(
        "local Docker",
        "docker exec killed mid-send",
        "fresh",
        &bundle,
        &ended,
        &seen,
    );
    assert!(ended.link_ended(), "the link ended: {}", ended.said());
    assert!(seen.running, "the runner runs on");
    assert!(
        !seen.took(ended.transfer),
        "its host took nothing of it: {:?}",
        seen.transfer_lines
    );
}

/// **The link renewed ahead of its limit while a take runs** (D9.3's fifth cause, the hourly
/// renewal, brought forward): the new link comes up, and the one the send is on is ended once
/// the ping's deadline has passed, whatever it still carries (`hostlink::keep`'s `hold`), so
/// the send ends with it.
#[test]
fn a_link_renewed_mid_send_ends_the_send_on_the_old_link_after_the_ping_deadline() {
    purlis_core::unsteered!();
    let Some((docker, image, _settings)) = engine() else {
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    let mut removes = Removes::new(&docker);
    let (key, desktop) = first_send::desktop_key();
    let (made, runner) = made(
        &docker,
        &image,
        &pool(),
        DEFAULT_MEMORY,
        None,
        &desktop,
        &mut removes,
    );
    // An hour and 30 s, brought down to 2 s and 3 s: the renewal comes 2 s after the link, and
    // the link before it ends 3 s after that.
    let liveness = Liveness {
        ping_every: Duration::from_secs(1),
        deadline: Duration::from_secs(3),
        renew_after: Some(Duration::from_secs(2)),
    };
    let (ended, seen) = sent(&docker, &made, &key, runner, liveness, &bundle, None);
    first_send::row(
        "local Docker",
        "link renewed mid-send",
        "fresh",
        &bundle,
        &ended,
        &seen,
    );
    assert!(ended.link_ended(), "the link ended: {}", ended.said());
    assert!(seen.running, "the runner runs on");
}
