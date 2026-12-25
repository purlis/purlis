// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One conformance suite, and every driver passes all of it** (#10264, ruling 15 on #7180).
//!
//! Each case is a function that takes a [`Rig`]: a [`Driver`] and this desktop's identity, and
//! nothing that says which driver it is. A driver joins the suite by making a rig and running
//! every case on it, in a module of its own below, so a case is written once.
//!
//! - **On Docker** it needs Docker and a runner image of this build, named by digest in
//!   `DOCKER_POOL_TEST_IMAGE` (`tests/parity/build-images.sh`), as every test of a Docker pool's
//!   runner does: CI's `parity` job has both, and a missing one fails there. Elsewhere it says
//!   that it was skipped.
//! - **On an SSH host** (#10266) it needs a machine that boots systemd behind an sshd, and this
//!   build's `purlis` to install there: `SSH_RUNNER_SYSTEMD_TEST_ROUTE`,
//!   `SSH_RUNNER_SYSTEMD_TEST_MACHINE` and `SSH_RUNNER_TEST_PURLIS`, as
//!   `tests/ssh-runner/up-systemd.sh` sets them and CI's `remote-parity-routes` job runs it.

#![cfg(unix)]

use std::io::Write as _;
use std::time::{Duration, Instant};

use purlis_core::dockerpool::{Docker, Image};
use purlis_core::driver::{Asleep, Asset, Driver, Here, OnDocker, OnSshHost, Place, Starting};
use purlis_core::runners::{FreshOf, Pool, Set};
use purlis_host::CommandConnector;
use purlis_session_protocol::hostlink::{
    self, Handshake, Identity, LinkKey, Linked, Liveness, Pinned,
};
use purlis_session_protocol::link::Acceptor;
use purlis_session_protocol::session::{Client, Events};

use crate::support::remote_rig::{PATIENCE, PROJECT, chat, running, runtime};

/// **How long a chat may take to start** on a machine that is ready, its image pulled: from the
/// press until its program runs (ruling 3 on #7180, 2026-12-23).
const START_BUDGET: Duration = Duration::from_secs(5);

/// What a case is given.
struct Rig {
    driver: Box<dyn Driver>,
    device: String,
    key: LinkKey,
    /// Takes away what the rig made as it is dropped.
    _made: Box<dyn std::any::Any>,
}

impl Rig {
    fn desktop(&self) -> Pinned {
        Pinned {
            device: self.device.clone(),
            key: self.key.public(),
        }
    }

    fn identity(&self) -> Identity {
        Identity {
            device: self.device.clone(),
            key: LinkKey::from_private(self.key.private_half().unwrap()).unwrap(),
        }
    }
}

/// This desktop's client of the host at `place`, and the task that keeps its link.
async fn linked_to(rig: &Rig, place: &Place) -> (Client, tokio::task::JoinHandle<()>) {
    let (client, _views, kept) = linked_with_views(rig, place).await;
    (client, kept)
}

/// [`linked_to`], with the views the host opens on the link.
async fn linked_with_views(
    rig: &Rig,
    place: &Place,
) -> (Client, Acceptor, tokio::task::JoinHandle<()>) {
    let (client, views, _events, kept) = linked_with_events(rig, place).await;
    (client, views, kept)
}

/// [`linked_with_views`], with what the host tells its client.
async fn linked_with_events(
    rig: &Rig,
    place: &Place,
) -> (Client, Acceptor, Events, tokio::task::JoinHandle<()>) {
    let to = rig
        .driver
        .attach(place, Asleep::Wake, &rig.device)
        .expect("its place is reached");
    let mut connector =
        CommandConnector::checked(to.program, to.args, to.check).preparing(to.prepare);
    if let Some(within) = to.within {
        connector = connector.within(within);
    }
    let mut links = hostlink::keep_linked(
        connector,
        Handshake::THIS_BUILD,
        rig.identity(),
        to.pinned,
        Liveness::default(),
    );
    let (client, views, events) = match tokio::time::timeout(PATIENCE, links.next()).await {
        Ok(Some(Linked::Up(link))) => Client::new(*link),
        Ok(Some(Linked::Down(down))) => panic!("not linked: {}", down.why),
        Ok(None) => panic!("the kept link ended"),
        Err(_) => panic!("no link within the test's patience"),
    };
    let kept = tokio::spawn(async move { while links.next().await.is_some() {} });
    (client, views, events, kept)
}

/// **A chat starts within its time budget**: a place for it, a link there, its program running.
fn a_chat_starts_within_its_time_budget(rig: &Rig) {
    let desktop = rig.desktop();
    rig.driver.prepare(&desktop).expect("the machine is ready");
    let runtime = runtime();

    let pressed = Instant::now();
    let started = rig
        .driver
        .start(&Starting::New {
            chat: "01JCHAT0000000000000000000",
            of: FreshOf {
                plane: PROJECT.into(),
                workspace: "app".into(),
                root: None,
            },
            desktop: &desktop,
        })
        .expect("the chat has a place");
    let took = runtime.block_on(async {
        let (client, kept) = linked_to(rig, &started.place).await;
        // A start holds its project on the runner first, so the budget counts that too.
        client
            .hold_project(PROJECT, "")
            .await
            .expect("the runner holds the project");
        let id = chat(&client, "hello").await;
        assert_eq!(running(&client).await, [id], "its program runs there");
        let took = pressed.elapsed();
        kept.abort();
        took
    });
    runtime.shutdown_timeout(Duration::from_secs(5));

    let listed = rig.driver.list().expect("its places are listed");
    assert!(
        listed.iter().any(|one| one.place == started.place),
        "the chat's place is listed"
    );
    rig.driver
        .stop(&started.place)
        .expect("the chat's place is let go of");
    assert!(
        took <= START_BUDGET,
        "the chat took {took:?} to start, over its budget of {START_BUDGET:?}"
    );
}

mod on_docker {
    use super::*;

    /// A Docker pool on this machine, not made yet, and what takes it away again.
    struct Made {
        docker: Docker,
        config: tempfile::TempDir,
        name: String,
        _settings: tempfile::TempDir,
    }

    impl Drop for Made {
        fn drop(&mut self) {
            if let Err(why) =
                purlis_core::pools::remove(self.config.path(), &self.docker, &self.name, None)
            {
                // `eprintln!` is disallowed (clippy.toml): name the stream.
                let _ = writeln!(
                    std::io::stderr(),
                    "the pool {} was not removed: {why}",
                    self.name
                );
            }
        }
    }

    fn rig() -> Option<Rig> {
        let image = crate::support::real_infra::fixture_or_skip(
            "a runner image of this build on a local Docker",
            "DOCKER_POOL_TEST_IMAGE (tests/parity/build-images.sh)",
            std::env::var("DOCKER_POOL_TEST_IMAGE").ok(),
        )?;
        let image = Image::pinned(&image).expect("the image is named by digest");
        let settings = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        let docker =
            Docker::at(std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()))
                .with_settings_in(settings.path().join("docker-settings"));
        let name = format!("test-{}", ulid::Ulid::generate().to_string().to_lowercase());
        let pool = Pool::new(&name, image, Set::default()).expect("a pool");
        let here = Here::with_docker(config.path(), &docker);
        Some(Rig {
            driver: Box::new(OnDocker::adding(here, pool, docker.clone())),
            device: "01JA0DESKT0P00000000000000".into(),
            key: LinkKey::generate().unwrap(),
            _made: Box::new(Made {
                docker,
                config,
                name,
                _settings: settings,
            }),
        })
    }

    #[test]
    fn a_chat_starts_within_its_time_budget() {
        purlis_core::unsteered!();
        let Some(rig) = rig() else { return };
        super::a_chat_starts_within_its_time_budget(&rig);
    }
}

mod on_an_ssh_host {
    use std::sync::Arc;

    use purlis_core::runners::HostPool;
    use purlis_core::sshroute::{self, Route, connect};

    use super::*;
    use crate::support::remote_rig::{as_root, verified};

    mod pushes;
    mod refusals;

    const VERSION: &str = "0.0.1-conform.1";

    /// The machine stays the peer of the desktop it was paired with, and each test of it is a
    /// desktop of its own: purlis's own folder there goes, as on a machine purlis was never on.
    fn forget_every_pairing(machine: &str) {
        let (gone, said) = as_root(
            machine,
            "rm -rf /home/keeper/.config/purlis /home/keeper/.config/charter",
        );
        assert!(gone, "{said}");
    }

    /// The rig, the machine's container, for what only its root sees, where this desktop keeps
    /// its pools, and the pool's driver as itself.
    fn rig() -> Option<(Rig, String, std::path::PathBuf, OnSshHost)> {
        let (route, machine, purlis) = crate::support::real_infra::fixture_or_skip(
            "a machine that boots systemd, behind an sshd",
            "tests/ssh-runner/up-systemd.sh",
            (|| {
                Some((
                    std::env::var("SSH_RUNNER_SYSTEMD_TEST_ROUTE").ok()?,
                    std::env::var("SSH_RUNNER_SYSTEMD_TEST_MACHINE").ok()?,
                    std::env::var("SSH_RUNNER_TEST_PURLIS").ok()?,
                ))
            })(),
        )?;
        let route = Route::parse(&route).expect("a route");
        forget_every_pairing(&machine);
        let bytes = Arc::new(std::fs::read(purlis).expect("purlis"));
        let settings = tempfile::Builder::new()
            .prefix("cf")
            .tempdir_in("/tmp")
            .expect("a folder");
        let config = tempfile::tempdir().unwrap();
        let ssh = sshroute::ssh_here().expect("the system's ssh");
        let resolved = connect::resolve(&ssh, &route).expect("resolved");
        let key =
            connect::meet(&ssh, &route, &resolved, settings.path()).expect("the machine is met");
        let pool = HostPool::new("conform", route, key).expect("a pool");
        let here = Here::with_no_program(config.path());
        let asset = Arc::new(move |target| {
            Ok(Asset {
                verified: verified(&bytes, VERSION, target),
                bytes: Arc::clone(&bytes),
            })
        });
        let through =
            |driver: OnSshHost| driver.through(ssh.clone(), settings.path().to_path_buf());
        let made = Made {
            machine: machine.clone(),
            driver: through(OnSshHost::of(here.clone(), "conform")),
        };
        let its_own = through(OnSshHost::of(here.clone(), "conform"));
        let driver = through(OnSshHost::adding(here, pool, asset));
        let keeps = config.path().to_path_buf();
        Some((
            Rig {
                driver: Box::new(driver),
                device: "01JA0DESKT0P00000000000000".into(),
                key: LinkKey::generate().unwrap(),
                _made: Box::new((made, settings, config)),
            },
            machine,
            keeps,
            its_own,
        ))
    }

    /// The host the rig had the machine keep, taken back before its folders go.
    struct Made {
        machine: String,
        driver: OnSshHost,
    }

    impl Drop for Made {
        fn drop(&mut self) {
            if let Err(why) = self.driver.take_back() {
                // `eprintln!` is disallowed (clippy.toml): name the stream.
                let _ = writeln!(std::io::stderr(), "the host was not taken back: {why}");
            }
            forget_every_pairing(&self.machine);
        }
    }

    #[test]
    fn a_chat_starts_within_its_time_budget() {
        purlis_core::unsteered!();
        let Some((rig, machine, ..)) = rig() else {
            return;
        };
        super::a_chat_starts_within_its_time_budget(&rig);
        // The chat is a unit of its own, not a child in the host's (ruling 8 on #7180).
        let (_, groups) = as_root(
            &machine,
            "for p in $(pgrep -u keeper -f '^sleep 6000$'); do cat /proc/$p/cgroup; done",
        );
        assert!(
            groups.contains("/purlis-chat-") && !groups.contains("purlis-runner-"),
            "the chat's control group: {groups:?}"
        );
    }

    /// What a failed add or a removed pool leaves on the machine is no reason to refuse it
    /// (D-10266-9): the real purlis there pairs again, as the machine it was.
    #[test]
    fn a_machine_whose_pool_was_forgotten_is_added_again_as_itself() {
        purlis_core::unsteered!();
        let Some((rig, _machine, config, _)) = rig() else {
            return;
        };
        let desktop = rig.desktop();
        rig.driver.prepare(&desktop).expect("it is added");
        let before = rig.driver.list().expect("listed");
        assert_eq!(before.len(), 1, "the pool keeps its one runner");
        purlis_core::runners::forget_pool(&config, "conform").expect("the pool is forgotten");
        assert!(rig.driver.list().expect("listed").is_empty());
        rig.driver.prepare(&desktop).expect("it is added again");
        let after = rig.driver.list().expect("listed");
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].place, before[0].place, "with its own id and key");
    }
}
