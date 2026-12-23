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

#![cfg(unix)]

use std::io::Write as _;
use std::time::{Duration, Instant};

use purlis_core::dockerpool::{Docker, Image};
use purlis_core::driver::{Asleep, Driver, Here, OnDocker, Starting};
use purlis_core::runners::{FreshOf, Pool, Set};
use purlis_host::CommandConnector;
use purlis_session_protocol::hostlink::{
    self, Handshake, Identity, LinkKey, Linked, Liveness, Pinned,
};
use purlis_session_protocol::session::Client;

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
    let to = rig
        .driver
        .attach(&started.place, Asleep::Wake, &desktop.device)
        .expect("its place is reached");
    let mut connector =
        CommandConnector::checked(to.program, to.args, to.check).preparing(to.prepare);
    if let Some(within) = to.within {
        connector = connector.within(within);
    }
    let took = runtime.block_on(async {
        let mut links = hostlink::keep_linked(
            connector,
            Handshake::THIS_BUILD,
            rig.identity(),
            to.pinned,
            Liveness::default(),
        );
        let client = match tokio::time::timeout(PATIENCE, links.next()).await {
            Ok(Some(Linked::Up(link))) => Client::new(*link).0,
            Ok(Some(Linked::Down(down))) => panic!("not linked: {}", down.why),
            Ok(None) => panic!("the kept link ended"),
            Err(_) => panic!("no link within the test's patience"),
        };
        let kept = tokio::spawn(async move { while links.next().await.is_some() {} });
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
