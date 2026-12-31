// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool's disk is asked over a link the window keeps already** (#10756): none is opened to
//! ask, since a link wakes a suspended runner.

use std::path::Path;
use std::sync::atomic::AtomicU32;

use purlis_core::pooldisk::RunnersPart;
use purlis_host::{ChatsHere, Clears, Short};
use purlis_session_protocol::session::{DiskHeld, Holder, HolderKind};

use super::*;

const GB: u64 = 1_000_000_000;

/// A runner with 21 GB free of 387 GB, which counts how often it was asked to measure.
#[derive(Clone, Default)]
struct Runner {
    measured: Arc<AtomicU32>,
}

fn held() -> DiskHeld {
    DiskHeld {
        free: Some(21 * GB),
        size: Some(387 * GB),
        holders: Some(vec![Holder {
            kind: HolderKind::Caches,
            bytes: 12 * GB,
        }]),
    }
}

impl Clears for Runner {
    fn look(&self, _: &dyn ChatsHere) -> Duration {
        Duration::from_secs(3600)
    }

    fn short(&self, _: &Path, _: u64) -> Option<Short> {
        None
    }

    fn make_room(&self, _: &dyn ChatsHere, _: u64, _: Duration) {}

    fn holders(&self, _: &Path) -> Option<Vec<Holder>> {
        None
    }

    fn disk_held(&self, _: &Path, measure: bool) -> DiskHeld {
        if measure {
            self.measured.fetch_add(1, Ordering::SeqCst);
            return held();
        }
        DiskHeld {
            holders: None,
            ..held()
        }
    }
}

fn connected(runner: &Runner, runtime: &tokio::runtime::Runtime) -> Arc<Connection> {
    let hosting = || Hosting::running_with(ComposesNothing, StandIns::default());
    let projects = tempfile::tempdir().unwrap().keep();
    in_memory_with_a_runner(
        hosting(),
        hosting()
            .keeping_projects_in(projects)
            .clearing_with(runner.clone()),
        runtime,
    )
}

#[test]
fn a_pool_with_no_link_kept_is_not_asked_and_no_link_is_opened_for_it() {
    let runtime = a_runtime();
    let runner = Runner::default();
    let connection = connected(&runner, &runtime);
    let builds = connection.to_a_pool("builds");
    assert_eq!(connection.pools_disk_held("builds"), RunnersPart::NotLinked);
    assert!(connection.pools_disk_free("builds").is_err());
    assert!(!connection.keeps_a_link_to("builds"));
    assert!(builds.held_link_of(Path::new("/planes/a")).is_none());
}

#[test]
fn a_pool_is_asked_over_the_link_its_chats_use_and_only_the_page_measures() {
    let runtime = a_runtime();
    let runner = Runner::default();
    let connection = connected(&runner, &runtime);
    let link = connection
        .to_a_pool("builds")
        .of_project(Path::new("/planes/a"), Duration::from_secs(5))
        .unwrap();

    assert_eq!(
        connection.pools_disk_free("builds").unwrap(),
        (21 * GB, 387 * GB)
    );
    assert_eq!(runner.measured.load(Ordering::SeqCst), 0);
    assert_eq!(
        connection.pools_disk_held("builds"),
        RunnersPart::Said(held())
    );
    assert_eq!(runner.measured.load(Ordering::SeqCst), 1);
    assert_eq!(connection.pools_disk_held("other"), RunnersPart::NotLinked);

    link.end();
    assert_eq!(connection.pools_disk_held("builds"), RunnersPart::NotLinked);
}

/// An older runner shares the disk, so it says what is free, and never what the page lists.
#[test]
fn an_older_runners_link_says_what_is_free_alone() {
    let runtime = a_runtime();
    let runner = Runner::default();
    let connection = connected(&runner, &runtime);
    let _link = connection
        .to_a_pool("builds/older")
        .of_project(Path::new("/planes/a"), Duration::from_secs(5))
        .unwrap();
    assert_eq!(
        connection.pools_disk_free("builds").unwrap(),
        (21 * GB, 387 * GB)
    );
    assert_eq!(connection.pools_disk_held("builds"), RunnersPart::NotLinked);
}

#[test]
fn a_runner_from_before_the_question_is_not_asked_and_is_said_to_be_older() {
    use purlis_session_protocol::version::{Speaks, Version};
    let knows = session::KNOWS_DISK_HELD;
    let older = Speaks::new([Version {
        minor: knows.minor - 1,
        ..knows
    }]);
    let runtime = a_runtime();
    let runner = Runner::default();
    let hosting =
        Hosting::running_with(ComposesNothing, StandIns::default()).clearing_with(runner.clone());
    let link = runtime
        .block_on(async {
            let (a, b) = tokio::io::duplex(1 << 20);
            let client =
                a_bare_link_speaking(a, b, hosting, || {}, session::speaks(), older).await?;
            HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
        })
        .expect("the window speaks to the runner");
    assert_eq!(link.disk_held(true), RunnersPart::OlderVersion);
    assert_eq!(runner.measured.load(Ordering::SeqCst), 0);
}
