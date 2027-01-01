// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Docker on another machine behind an sshd, as the remote parity job's rig makes it**
//! (`tests/remote-docker/up.sh`, #6266): the fixture its variables name, the machine trusted as
//! Trust this machine does, and its engine reached through the pool's forward. Shared by the
//! SSH route's own tests and the whole first send's remote matrix (#9340).

use std::path::PathBuf;

use purlis_core::dockerpool::Docker;
use purlis_core::runners::Remote;
use purlis_core::sshroute::connect::{self, Finding};
use purlis_core::sshroute::{self, HostKey, Pin, Route, forward, pool};

pub struct Fixture {
    pub route: Route,
    pub sshd: String,
    pub dind: String,
    pub ssh: PathBuf,
    pub docker: Docker,
    pub folders: tempfile::TempDir,
}

impl Fixture {
    pub fn engine_links(&self) -> PathBuf {
        self.folders.path().join("l")
    }

    pub fn settings_in(&self) -> PathBuf {
        self.folders.path().join("s")
    }
}

/// The fixture, or a SKIP line on a laptop and a failure where `PURLIS_PARITY` is set (#7188).
pub fn fixture() -> Option<Fixture> {
    crate::support::real_infra::fixture_or_skip(
        "Docker on another machine, over SSH",
        "tests/remote-docker/up.sh",
        fixture_set_by_up(),
    )
}

pub fn fixture_set_by_up() -> Option<Fixture> {
    let route = std::env::var("REMOTE_DOCKER_TEST_ROUTE").ok()?;
    let sshd = std::env::var("REMOTE_DOCKER_TEST_SSHD").ok()?;
    let dind = std::env::var("REMOTE_DOCKER_TEST_DIND").ok()?;
    // A short folder: a socket's path is held to 103 bytes.
    let folders = tempfile::Builder::new()
        .prefix("rd")
        .tempdir_in("/tmp")
        .expect("a folder");
    Some(Fixture {
        route: Route::parse(&route).expect("a route"),
        sshd,
        dind,
        ssh: sshroute::ssh_here().expect("the system's ssh"),
        docker: Docker::at(std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()))
            .with_settings_in(folders.path().join("s")),
        folders,
    })
}

/// What `docker exec <container> sh -c <script>` printed, on this machine's own Docker.
pub fn exec_in(container: &str, script: &str) -> String {
    let out = purlis_core::forklock::output(
        std::process::Command::new("docker").args(["exec", container, "sh", "-c", script]),
    )
    .expect("docker runs");
    assert!(out.status.success(), "{script}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The sshd's host key, as its file holds it.
pub fn sshd_key(fixture: &Fixture) -> HostKey {
    HostKey::parse(&exec_in(
        &fixture.sshd,
        "cat /etc/ssh/ssh_host_ed25519_key.pub",
    ))
    .expect("the sshd's key")
}

/// The machine met, its socket found and its engine read through a forward: Trust this machine.
pub fn trusted(fixture: &Fixture, pool: &str) -> Remote {
    let key = connect::meet(
        &fixture.ssh,
        &fixture.route,
        &connect::resolve(&fixture.ssh, &fixture.route).expect("resolved"),
        &fixture.settings_in(),
    )
    .expect("met");
    let found = connect::probe(
        &fixture.ssh,
        &fixture.route,
        pool,
        &key,
        &fixture.settings_in(),
        &connect::resolve(&fixture.ssh, &fixture.route).expect("resolved"),
    )
    .expect("its socket is found");
    let opening = forward::Opening {
        ssh: &fixture.ssh,
        route: &found,
        pool,
        key: &key,
        engine_links: &fixture.engine_links(),
        settings_in: &fixture.settings_in(),
    };
    let engine = connect::engine_pin(&fixture.docker, &opening).expect("its engine answers");
    Remote {
        route: found,
        pin: Pin {
            host_key: key,
            engine,
        },
    }
}

pub fn through(fixture: &Fixture, pool: &str, remote: &Remote) -> Result<Docker, Finding> {
    pool::docker_through(
        &fixture.docker,
        &fixture.ssh,
        pool,
        remote,
        &fixture.engine_links(),
        &fixture.settings_in(),
    )
}

/// The fixture, or nothing where this machine has none. **Where `PURLIS_PARITY` is set a missing
/// fixture fails the test** (below says which jobs set it): a
/// parity job that ran nothing and passed would say nothing was checked. `ci.yml` sets
/// `PURLIS_PARITY` in its `parity`, `remote-parity-routes` and `remote-parity-faults` jobs; only
/// the last two start this fixture and run the tests that need it. The general test job has `CI` set and no fixture, so it is
/// `PURLIS_PARITY` that says the fixture is promised.
pub fn fixture_or_fail_in_ci(needs: &[&str]) -> Option<Fixture> {
    let missing: Vec<&str> = needs
        .iter()
        .copied()
        .filter(|name| std::env::var_os(name).is_none())
        .collect();
    if !missing.is_empty() {
        assert!(
            std::env::var_os("PURLIS_PARITY").is_none(),
            "the remote parity fixture is missing in the parity job: {} not set",
            missing.join(", ")
        );
        return None;
    }
    fixture()
}
