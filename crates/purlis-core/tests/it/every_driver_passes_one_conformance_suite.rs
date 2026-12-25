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
    Asleep, Asset, Attachment, Driver, Here, OnDocker, OnSshHost, Place, Release, Starting,
};
use purlis_core::runners::{FreshOf, Pool, Set};
use purlis_host::CommandConnector;
use purlis_session_protocol::hostlink::{
    self, Handshake, Identity, LinkKey, Linked, Liveness, Pinned,
};
use purlis_session_protocol::link::Acceptor;
use purlis_session_protocol::session::{self, Client, Events};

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
    // Its own runs of ssh or docker wait on the machine, off this runtime's own work.
    let to = tokio::task::block_in_place(|| rig.driver.attach(place, Asleep::Wake, &rig.device))
        .expect("its place is reached");
    let (client, views, _events, kept) = linked(rig, to).await;
    (client, views, kept)
}

/// A client of the host at `to`, the views it opens, what it pushes, and the task that keeps their
/// link.
async fn linked(
    rig: &Rig,
    to: Attachment,
) -> (Client, Acceptor, Events, tokio::task::JoinHandle<()>) {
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

    use super::*;
    use crate::support::remote_rig::{as_root, verified};

    mod pushes;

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

    /// The Node a project here declares, which is not the machine's ([`THE_MACHINES_NODE`]).
    const DECLARED_NODE: &str = "24.1.0";

    /// What the machine's own `node` answers.
    const THE_MACHINES_NODE: &str = "v0.0.1-the-machines";

    /// The host a Node install downloads from.
    const NODES_HOST: &str = "nodejs.org";

    /// The chat, in a stand-in Claude Code: it runs `node` and says what came of it.
    const THE_CHATS_SCRIPT: &str = r#"#!/bin/sh
for word in "$@"; do [ "$word" = --version ] && { echo '2.1.283 (Claude Code)'; exit 0; }; done
node --version >node-out 2>node-err; code=$?
{ echo "exit $code"; cat node-out node-err; } >node-said.part
mv node-said.part node-said
exec sleep 6000
"#;

    /// Runs `script` on the machine as its root, and answers what it printed.
    fn ran(machine: &str, script: &str) -> String {
        let (ran, said) = as_root(machine, script);
        assert!(ran, "{script}\n{said}");
        said
    }

    /// Puts `text` at `path` on the machine, `owner`'s, with `mode`.
    fn put(machine: &str, path: &str, owner: &str, mode: &str, text: &str) {
        use base64::Engine as _;
        let text = base64::engine::general_purpose::STANDARD.encode(text);
        ran(
            machine,
            &format!(
                "echo {text} | base64 -d >'{path}' && chown {owner}: '{path}' \
                 && chmod {mode} '{path}'"
            ),
        );
    }

    /// The machine with the pinned mise, a stand-in Claude Code and a `node` of its own, and no
    /// tool installed for any project.
    fn with_mise(machine: &str) {
        let script =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/ssh-runner/mise.sh");
        let there = purlis_core::forklock::output(std::process::Command::new(script).arg(machine))
            .expect("mise.sh runs");
        assert!(
            there.status.success(),
            "{}",
            String::from_utf8_lossy(&there.stderr)
        );
        ran(
            machine,
            "rm -rf /home/keeper/.local/share/purlis/cache-homes",
        );
        put(
            machine,
            "/usr/local/bin/claude",
            "root",
            "0755",
            THE_CHATS_SCRIPT,
        );
        let node = format!("#!/bin/sh\necho {THE_MACHINES_NODE}\n");
        put(machine, "/usr/local/bin/node", "root", "0755", &node);
    }

    /// Starts a sandboxed chat in a project there that declares [`DECLARED_NODE`] and may reach
    /// `hosts`, and answers what its `node` said once it has, or the first hosts purlis's proxy
    /// refused it or asks the person about.
    fn nodes_answer(rig: &Rig, machine: &str, hosts: &[&str]) -> Result<String, String> {
        let desktop = rig.desktop();
        rig.driver.prepare(&desktop).expect("the machine is ready");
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
        let runtime = runtime();
        let answer = runtime.block_on(async {
            let (client, _views, mut events, kept) = linked(rig, to).await;
            client
                .subscribe(session::Since::new())
                .await
                .expect("subscribed");
            client
                .hold_project(PROJECT, "")
                .await
                .expect("the runner holds the project");
            let root = ran(
                machine,
                &format!("find /home/keeper -type d -path '*/projects/{PROJECT}' | head -n 1"),
            );
            let root = root.trim();
            assert!(!root.is_empty(), "the runner holds the project somewhere");
            let manifest = format!(
                "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"toolchains\"]\n\
                 hosts = {hosts:?}\n"
            );
            let declares = format!("[tools]\nnode = \"{DECLARED_NODE}\"\n");
            for (name, text) in [("purlis.toml", manifest), ("mise.toml", declares)] {
                put(machine, &format!("{root}/{name}"), "keeper", "0644", &text);
            }
            ran(machine, &format!("rm -f {root}/node-said"));
            client
                .keep_profile(session::ProfileToKeep {
                    name: "work".into(),
                    harness: "claude".into(),
                    sandbox_only: true,
                    pinned: None,
                    settings: None,
                    settings_staged: None,
                    settings_changed: None,
                })
                .await
                .expect("the runner keeps the profile");
            let chat = client
                .start_program(session::StartProgram {
                    program: Some(ulid::Ulid::generate().to_string()),
                    run: Some(ulid::Ulid::generate().to_string()),
                    profile: Some("work".into()),
                    ..session::StartProgram::of(PROJECT, session::ProgramKind::Harness)
                })
                .await
                .expect("the chat starts in its sandbox");
            let deadline = Instant::now() + PATIENCE;
            let answer = loop {
                assert!(Instant::now() < deadline, "node never answered");
                if let Ok(Some(session::Told::Pushed(session::Pushed::Sandbox { told, .. }))) =
                    tokio::time::timeout(Duration::from_secs(2), events.recv()).await
                {
                    match told {
                        session::SandboxTold::Refused { host, .. } => break Err(host),
                        session::SandboxTold::Asked { targets } => break Err(targets.join(" ")),
                        _ => {}
                    }
                }
                let (there, said) = as_root(machine, &format!("cat {root}/node-said"));
                if there {
                    break Ok(said);
                }
            };
            client.stop(&chat).await.expect("the chat stops");
            kept.abort();
            answer
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
        rig.driver
            .stop(&started.place)
            .expect("the chat's place is let go of");
        answer
    }

    /// **A declared Node is the one the chat runs, installed once** (#10270): the first chat
    /// installs it from nodejs.org, and a second, which may not reach that host, runs it.
    #[test]
    #[ignore = "waits for a person to pin mise in tests/ssh-runner/mise.sh (#10270)"]
    fn a_chat_runs_the_node_its_project_declares_and_a_second_runs_it_without_a_download() {
        purlis_core::unsteered!();
        let Some((rig, machine, _, _)) = rig() else {
            return;
        };
        with_mise(&machine);
        let declared = Ok(format!("exit 0\nv{DECLARED_NODE}\n"));
        assert_eq!(nodes_answer(&rig, &machine, &[NODES_HOST]), declared);
        assert_eq!(nodes_answer(&rig, &machine, &[]), declared, "installed");
    }

    /// **An install goes only where the policy lets the chat go** (#10270): the refusal names the
    /// host.
    #[test]
    #[ignore = "waits for a person to pin mise in tests/ssh-runner/mise.sh (#10270)"]
    fn an_install_from_a_host_the_policy_does_not_allow_is_refused_by_name() {
        purlis_core::unsteered!();
        let Some((rig, machine, _, _)) = rig() else {
            return;
        };
        with_mise(&machine);
        let refused = nodes_answer(&rig, &machine, &[]).expect_err("nothing is installed");
        assert!(refused.contains(NODES_HOST), "{refused}");
    }
}
