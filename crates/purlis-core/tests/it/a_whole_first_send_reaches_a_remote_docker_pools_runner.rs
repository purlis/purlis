// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A whole first send to a Docker pool's runner on another machine, over SSH, cell by cell**
//! (#9340, B2 of the code-to-runners effort, D9.3 and D9.4): the remote half of the reproduction
//! matrix of the send that failed on 2026-12-09, on the remote parity job's rig
//! (`tests/remote-docker/up.sh`: `docker:dind` behind an sshd, with 40 ms ± 10 ms of latency and
//! 1 % loss), each send crossing the pool's own SSH forward.
//!
//! - purlis's own history and a generated repository of [`GENERATED_MIB`] MiB, each to a fresh
//!   runner and then to its successor made beside it, at the pool's default memory and at half
//!   of it: each is taken, with no out-of-memory kill in the runner's cgroup;
//! - the SSH forward cut mid-send (`tests/remote-faults/faults.sh drop` on the sshd): the link
//!   ends under the send, and the runner runs on.
//!
//! It runs in CI's `remote-parity-faults` job, one test at a time: the drop changes the sshd.
//! Without the rig it runs nothing and passes, except where `PURLIS_PARITY` is set.

#![cfg(unix)]

use std::time::Duration;

use purlis_core::dockerpool::{self, Docker, Image, Limits, Made, Runner};
use purlis_core::runners::Remote;
use purlis_core::sshroute::forward;
use purlis_session_protocol::hostlink::{LinkKey, Liveness, Pinned};

use crate::support::first_send::{
    self, Bundle, Ended, Evidence, Fault, GENERATED_MIB, PROJECT, Removes, send_whole,
};
use crate::support::remote_docker::{Fixture, fixture_or_fail_in_ci, through, trusted};

const DEFAULT_MEMORY: u64 = 4096;
const HALF_MEMORY: u64 = DEFAULT_MEMORY / 2;

/// The rig, trusted as pool `pool`, its engine reached through a forward, and the runner image
/// of this build there; `None` on a laptop without them.
fn rig(pool: &str) -> Option<(Fixture, Remote, Docker, Image)> {
    let fixture = fixture_or_fail_in_ci(&[
        "REMOTE_DOCKER_TEST_ROUTE",
        "REMOTE_DOCKER_TEST_SSHD",
        "REMOTE_DOCKER_TEST_DIND",
        "DOCKER_POOL_TEST_IMAGE",
    ])?;
    let image = Image::pinned(&std::env::var("DOCKER_POOL_TEST_IMAGE").unwrap())
        .expect("the image is named by digest");
    let remote = trusted(&fixture, pool);
    forward::let_go_of_all();
    let docker = through(&fixture, pool, &remote).expect("the forward opens");
    first_send::heading();
    Some((fixture, remote, docker, image))
}

fn pool() -> String {
    format!("b2r-{}", ulid::Ulid::generate().to_string().to_lowercase())
}

/// A runner named `name` there, limited to `memory_mib`, made and paired.
fn made(
    docker: &Docker,
    image: &Image,
    name: &str,
    memory_mib: u64,
    desktop: &Pinned,
    removes: &mut Removes,
) -> (Made, Pinned) {
    let (user, home) = docker.declared(image).expect("the image declares its user");
    let runner = Runner::new(name, image.clone(), user, &home)
        .unwrap()
        .limited(Limits::new(2000, memory_mib, 1024, 1024).unwrap());
    let made = docker.make(&runner).expect("the runner is made there");
    removes.made.push(made.clone());
    let pinned = docker.pair(&made, desktop).expect("the runner is paired");
    (made, pinned)
}

/// One whole send of `bundle` over the forward, `fault` put under it; how it ended.
fn sent(
    docker: &Docker,
    made: &Made,
    key: &LinkKey,
    runner: Pinned,
    bundle: &Bundle,
    fault: Option<Fault>,
) -> Ended {
    let runtime = first_send::runtime();
    let ended = runtime.block_on(async {
        let (client, mut streams) =
            first_send::linked(docker, made, key, runner, Liveness::default()).await;
        client
            .hold_project(PROJECT, "")
            .await
            .expect("the runner holds the project");
        send_whole(&client, &mut streams, 1, bundle, fault).await
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
    ended
}

/// **A fresh runner there and then its successor, made beside it, each take `bundle` whole**
/// over the forward at `memory_mib`, with no out-of-memory kill in either's cgroup.
fn fresh_then_successor(pool: &str, bundle: &Bundle, memory_mib: u64) {
    let Some((_fixture, _remote, docker, image)) = rig(pool) else {
        return;
    };
    let mut removes = Removes::new(&docker);
    let (key, desktop) = first_send::desktop_key();
    let cell = format!("whole first send, memory {memory_mib} MiB");
    for (kind, name) in [
        ("fresh", pool.to_owned()),
        ("successor", dockerpool::successor_name(pool, &image)),
    ] {
        let (made, runner) = made(&docker, &image, &name, memory_mib, &desktop, &mut removes);
        let ended = sent(&docker, &made, &key, runner, bundle, None);
        let seen = Evidence::of(&docker, &made);
        first_send::row("Docker over SSH", &cell, kind, bundle, &ended, &seen);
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

/// The bundles are made before the rig is asked, so a laptop without it makes none.
fn rig_is_there() -> bool {
    crate::support::remote_docker::fixture_or_fail_in_ci(&[
        "REMOTE_DOCKER_TEST_ROUTE",
        "REMOTE_DOCKER_TEST_SSHD",
        "REMOTE_DOCKER_TEST_DIND",
        "DOCKER_POOL_TEST_IMAGE",
    ])
    .is_some()
}

#[test]
fn purlis_history_reaches_a_fresh_runner_and_its_successor_over_ssh_at_the_default_memory() {
    purlis_core::unsteered!();
    if !rig_is_there() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::purlis_history(scratch.path());
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    fresh_then_successor(&pool(), &bundle, DEFAULT_MEMORY);
}

#[test]
fn purlis_history_reaches_a_fresh_runner_and_its_successor_over_ssh_at_half_the_memory() {
    purlis_core::unsteered!();
    if !rig_is_there() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::purlis_history(scratch.path());
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    fresh_then_successor(&pool(), &bundle, HALF_MEMORY);
}

#[test]
fn a_generated_repository_reaches_a_fresh_runner_and_its_successor_over_ssh_at_the_default_memory()
{
    purlis_core::unsteered!();
    if !rig_is_there() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    fresh_then_successor(&pool(), &bundle, DEFAULT_MEMORY);
}

#[test]
fn a_generated_repository_reaches_a_fresh_runner_and_its_successor_over_ssh_at_half_the_memory() {
    purlis_core::unsteered!();
    if !rig_is_there() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    fresh_then_successor(&pool(), &bundle, HALF_MEMORY);
}

/// Runs `faults.sh --machine <machine> <verb>`; a verb that fails fails the test.
fn faults(machine: &str, verb: &str) {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/remote-faults/faults.sh"
    );
    let out = purlis_core::forklock::output(std::process::Command::new("bash").args([
        script,
        "--machine",
        machine,
        verb,
    ]))
    .expect("faults.sh runs");
    assert!(out.status.success(), "faults.sh {verb}: {out:?}");
}

/// Takes the fault off the sshd however the test ends.
struct Restores(String);

impl Drop for Restores {
    fn drop(&mut self) {
        faults(&self.0, "restore");
    }
}

/// **The SSH forward cut mid-send** (D9.3's fourth cause, on another machine): the sshd resets
/// every connection to it, so the forward the link crosses ends; the link ends under the send,
/// and the runner there runs on.
#[test]
fn the_ssh_forward_cut_mid_send_ends_the_link_and_the_runner_runs_on() {
    purlis_core::unsteered!();
    if !rig_is_there() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let repo = first_send::generated(scratch.path(), GENERATED_MIB);
    let bundle = first_send::bundled(&repo, &scratch.path().join("b"));
    let pool = pool();
    let Some((fixture, remote, docker, image)) = rig(&pool) else {
        return;
    };
    let mut removes = Removes::new(&docker);
    let (key, desktop) = first_send::desktop_key();
    let (made, runner) = made(
        &docker,
        &image,
        &pool,
        DEFAULT_MEMORY,
        &desktop,
        &mut removes,
    );
    let restores = Restores(fixture.sshd.clone());
    let cut = Fault {
        at: bundle.bytes / 2,
        put: Box::new({
            let sshd = fixture.sshd.clone();
            move || faults(&sshd, "drop")
        }),
    };
    let ended = sent(&docker, &made, &key, runner, &bundle, Some(cut));
    drop(restores);
    // The forward the cut ended is opened again to ask what the runner says of itself.
    forward::let_go_of_all();
    let again = through(&fixture, &pool, &remote).expect("the forward opens again");
    let seen = Evidence::of(&again, &made);
    first_send::row(
        "Docker over SSH",
        "SSH forward cut mid-send",
        "fresh",
        &bundle,
        &ended,
        &seen,
    );
    removes.docker = again;
    assert!(ended.link_ended(), "the link ended: {}", ended.said());
    assert!(seen.running, "the runner there runs on");
    assert!(
        !seen.took(ended.transfer),
        "its host took nothing of it: {:?}",
        seen.transfer_lines
    );
}
