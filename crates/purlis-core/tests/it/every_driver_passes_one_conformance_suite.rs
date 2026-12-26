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
use purlis_core::driver::{
    Asleep, Asset, Driver, Here, OnDocker, OnSshHost, Place, Release, Starting,
};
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

/// [`linked_to`], with the views the host opens on the link. A host that is just starting again is
/// dialled until it answers, within the test's patience.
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
    // Its own runs of ssh or docker wait on the machine, off this runtime's own work.
    let to = tokio::task::block_in_place(|| rig.driver.attach(place, Asleep::Wake, &rig.device))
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
    let mut why = "nothing was heard".to_owned();
    let up = tokio::time::timeout(PATIENCE, async {
        loop {
            match links.next().await {
                Some(Linked::Up(link)) => return *link,
                Some(Linked::Down(down)) => why = down.why.to_string(),
                None => panic!("the kept link ended: {why}"),
            }
        }
    })
    .await;
    let Ok(up) = up else {
        panic!("no link within the test's patience: {why}");
    };
    let (client, views, events) = Client::new(up);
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

/// **An update moves new chats and leaves the old ones running** (#10269): a chat on the version
/// before it runs on, the same program, reached where it was; the next chat's place is another; and
/// an update to the version there already moves nothing. `to` is the version to move to.
fn an_update_moves_new_chats_and_leaves_old_ones_running(rig: &Rig, to: &Release<'_>) {
    let desktop = rig.desktop();
    rig.driver.prepare(&desktop).expect("the machine is ready");
    let place = || {
        let new = Starting::New {
            chat: "01JCHAT0000000000000000000",
            of: FreshOf {
                plane: PROJECT.into(),
                workspace: "app".into(),
                root: None,
            },
            desktop: &desktop,
        };
        rig.driver.start(&new).expect("the chat has a place").place
    };
    let runtime = runtime();
    let old_place = place();
    runtime.block_on(async {
        let (old, kept) = linked_to(rig, &old_place).await;
        old.hold_project(PROJECT, "").await.expect("held");
        let id = chat(&old, "before the update").await;

        // Its own runs of ssh or docker wait on the machine, off this runtime's own work.
        let moved = tokio::task::block_in_place(|| rig.driver.update(to, &desktop))
            .expect("it moved")
            .expect("to a later version");
        assert_ne!(moved, old_place);
        assert_eq!(place(), moved, "a new chat's place is the new version's");
        assert_eq!(
            running(&old).await,
            std::slice::from_ref(&id),
            "the old chat runs on"
        );
        let (new, kept_new) = linked_to(rig, &moved).await;
        new.hold_project(PROJECT, "").await.expect("held");
        assert!(running(&new).await.is_empty(), "each has its own chats");
        let next = chat(&new, "after the update").await;
        assert_eq!(running(&new).await, [next]);

        // The link to the old one may drop: its place is still reached, by its own name.
        kept.abort();
        let (again, kept_again) = linked_to(rig, &old_place).await;
        assert_eq!(running(&again).await, [id], "and is reached again");
        let listed = rig.driver.list().expect("its places are listed");
        for place in [&old_place, &moved] {
            assert!(listed.iter().any(|one| one.place == *place), "{listed:?}");
        }
        assert_eq!(
            tokio::task::block_in_place(|| rig.driver.update(to, &desktop)).expect("looked"),
            None,
            "it is on that version already"
        );
        kept_new.abort();
        kept_again.abort();
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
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

    use purlis_core::driver::FindAsset;
    use purlis_core::runners::HostPool;
    use purlis_core::sshroute::{self, Route, connect};

    use purlis_session_protocol::session::{
        Answer, Beside, Command, Confine, ConfinePlan, ProgramKind, StartProgram, ViewKind,
    };

    use super::*;
    use crate::support::remote_rig::{as_root, shell_launch, until_within, verified};

    mod plugins;
    mod pushes;
    mod refusals;
    mod tools;

    const VERSION: &str = "0.0.1-conform.1";
    const NEWER: &str = "0.0.1-conform.2";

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
        let asset = this_builds_as(&bytes, VERSION);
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

    /// This build's purlis `bytes`, installed as `version`.
    fn this_builds_as(bytes: &Arc<Vec<u8>>, version: &'static str) -> FindAsset {
        let bytes = Arc::clone(bytes);
        Arc::new(move |target| {
            Ok(Asset {
                verified: verified(&bytes, version, target),
                bytes: Arc::clone(&bytes),
            })
        })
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

    /// The fixture has one purlis, so both versions are this build, as two versions installed side
    /// by side.
    #[test]
    fn an_update_moves_new_chats_and_leaves_old_ones_running() {
        purlis_core::unsteered!();
        let Some((rig, machine, ..)) = rig() else {
            return;
        };
        let purlis = std::env::var("SSH_RUNNER_TEST_PURLIS").expect("the rig has it");
        let bytes = Arc::new(std::fs::read(purlis).expect("purlis"));
        let to = Release::Purlis {
            version: NEWER,
            asset: &this_builds_as(&bytes, NEWER),
        };
        super::an_update_moves_new_chats_and_leaves_old_ones_running(&rig, &to);
        let (_, units) = as_root(
            &machine,
            "ls /home/keeper/.config/systemd/user | grep -c '^purlis-runner-.*service$'",
        );
        assert_eq!(units.trim(), "2", "each version's host is kept");
        let (_, plugins) = as_root(
            &machine,
            "find /home/keeper/.config -path '*/server/*/plugin/.claude-plugin/plugin.json' | wc -l",
        );
        assert_eq!(plugins.trim(), "2", "each version has its plugin beside it");
    }

    /// The one host the machine keeps, as its unit.
    fn its_unit(machine: &str) -> String {
        let (_, units) = as_root(
            machine,
            "ls /home/keeper/.config/systemd/user | grep '^purlis-runner-.*service$'",
        );
        units.trim().to_owned()
    }

    /// What the chat's proxy at `port` of the machine answers a host the chat does not list.
    fn its_proxy_says(machine: &str, port: u16) -> String {
        let asks = format!(
            "bash -c 'exec 3<>/dev/tcp/127.0.0.1/{port} && \
             printf \"CONNECT not-listed.example:443 HTTP/1.1\\r\\n\\r\\n\" >&3 && \
             timeout 10 head -n 1 <&3'"
        );
        as_root(machine, &asks).1.trim().to_owned()
    }

    /// What is on `program`'s terminal, read until `has` is there.
    async fn read_until(client: &Client, views: &mut Acceptor, program: &str, has: &str) -> String {
        use purlis_session_protocol::view::{Chunk, Viewer};
        client
            .attach_view(program, ViewKind::Terminal)
            .await
            .expect("its terminal is attached");
        let stream = views.accept().await.expect("the view comes");
        let mut view = Viewer::default().accept(stream).await.expect("a view");
        let mut read = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(20), async {
            while !String::from_utf8_lossy(&read).contains(has) {
                match view.next().await {
                    Some(Ok(Chunk::Snapshot(bytes) | Chunk::Live(bytes))) => read.extend(bytes),
                    _ => break,
                }
            }
        })
        .await;
        String::from_utf8_lossy(&read).into_owned()
    }

    /// **A chat survives its host's restart and is re-attached** (#10269): the host is restarted by
    /// its service manager, and then killed outright. Each time the chat is the same process under
    /// the same id, what it wrote while no host was there is on its terminal, and its sandbox's
    /// proxy answers on the port it had. A host that is stopped still ends it.
    #[test]
    fn a_chat_survives_a_restart_of_its_host_and_is_attached_again() {
        purlis_core::unsteered!();
        let Some((rig, machine, ..)) = rig() else {
            return;
        };
        let desktop = rig.desktop();
        rig.driver.prepare(&desktop).expect("the machine is ready");
        let place = rig.driver.list().expect("listed")[0].place.clone();
        let unit = its_unit(&machine);
        let as_keeper = |act: &str| format!("systemctl --user --machine=keeper@ {act} {unit}");
        let ticks = || {
            let (_, at) = as_root(&machine, "cat /home/keeper/ticks");
            at.trim().parse::<u32>().unwrap_or(0)
        };
        let host_is = || as_root(&machine, &as_keeper("show --property=MainPID --value")).1;
        let runtime = runtime();
        runtime.block_on(async {
            let (client, kept) = linked_to(&rig, &place).await;
            // As its desktop's host names its window: only that window is told of its chats.
            client.take_back(WINDOW).await.expect("its window is named");
            client.hold_project(PROJECT, "").await.expect("held");
            let confined = match client
                .call(Command::Confine(Box::new(a_confinement())))
                .await
                .expect("its sandbox's proxy starts")
            {
                Answer::Confined(confined) => confined,
                other => panic!("answered {other:?}"),
            };
            let mut launch = shell_launch(
                "n=0; while :; do n=$((n+1)); echo \"tick $n.\"; echo $n > /home/keeper/ticks; \
                 sleep 1; done"
                    .to_owned(),
            );
            launch.confinement = Some(confined.confinement.clone());
            let id = client
                .start_program(StartProgram {
                    launch: Some(launch),
                    ..StartProgram::of(PROJECT, ProgramKind::Shell)
                })
                .await
                .expect("the chat starts");
            let was = client.programs_of(PROJECT).await.expect("listed").remove(0);
            let refused = its_proxy_says(&machine, confined.http);
            assert!(refused.contains("403"), "its proxy answers: {refused:?}");
            kept.abort();

            for goes in [
                as_keeper("restart"),
                format!(
                    "kill -KILL $({})",
                    as_keeper("show --property=MainPID --value")
                ),
            ] {
                let before = host_is();
                let at = ticks();
                let (done, said) = as_root(&machine, &goes);
                assert!(done, "{goes}: {said}");
                tokio::task::block_in_place(|| {
                    until_within(PATIENCE, "another host serves", || {
                        let now = host_is();
                        now.trim() != "0" && now != before
                    });
                });

                let (client, mut views, kept) = linked_with_views(&rig, &place).await;
                client.take_back(WINDOW).await.expect("its window is back");
                client.hold_project(PROJECT, "").await.expect("held again");
                let held = client.programs_of(PROJECT).await.expect("listed");
                assert_eq!(held.len(), 1, "after {goes}: {held:?}");
                assert_eq!(
                    (&held[0].program, held[0].process, &held[0].exit),
                    (&id, was.process, &None),
                    "the same chat runs on after {goes}"
                );
                assert_eq!(held[0].confined, was.confined);
                assert_eq!(its_proxy_says(&machine, confined.http), refused);
                let missed = format!("tick {}.", at + 1);
                let screen = read_until(&client, &mut views, &id, &missed).await;
                assert!(
                    screen.contains(&missed),
                    "what it wrote as {goes} ran is on its terminal: {screen:?}"
                );
                kept.abort();
            }

            let (stopped, said) = as_root(&machine, &as_keeper("stop"));
            assert!(stopped, "{said}");
            let at = ticks();
            tokio::time::sleep(Duration::from_secs(3)).await;
            assert_eq!(ticks(), at, "a host that is stopped ends its chats");
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
    }

    /// The window the restarted chat is of.
    const WINDOW: &str = "01J9W1NDW00000000000000000";

    /// A sandbox's proxy for a chat that lists no host and asks nobody.
    fn a_confinement() -> Confine {
        Confine {
            confinement: "01J9CNFNMNT0000000000000000".into(),
            project: PROJECT.into(),
            plan: ConfinePlan {
                listed: Vec::new(),
                never: Vec::new(),
                withdrawn: Vec::new(),
                anything: false,
                tunnel_ports: vec![443],
                plain_ports: vec![80],
                any_port: false,
                beside: Beside::Wrapped,
                given: Vec::new(),
                forge: None,
            },
            asks: false,
            lifted: Vec::new(),
        }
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
