// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;

use purlis_core::dockerpool::Image;
use purlis_core::runners::{Pool, Set};
use purlis_core::secrets::keyring::FileStore;
use purlis_host::standin::StandIns;
use purlis_host::{Compose, Hosting, Routed, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{self, Client};

use super::*;

// The one gate every real-infrastructure test passes through (#7188, ruling 4), the file
// `purlis-core`'s tests use: a missing fixture fails where `PURLIS_PARITY` is set.
#[path = "../../../../crates/purlis-core/tests/support/real_infra.rs"]
mod real_infra;

const PATIENCE: Duration = Duration::from_secs(60);

struct Echo;

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<purlis_core::session::Spec, String> {
        Ok(purlis_core::session::Spec::new("/bin/echo", starting.size))
    }
}

/// A machine keeping its runners in `config`, its link key in a keyring file of the test's.
fn a_machine(config: &Path, docker: Docker) -> Machine {
    Machine {
        config: config.to_path_buf(),
        docker,
        keyring: Arc::new(FileStore::at(config.join("keyring.json"))),
    }
}

/// A `local-ui` link to `host`, served as the desktop's host serves each link it admits.
async fn a_window_of(host: Hosting) -> Client {
    let held = Credentials::mint().unwrap();
    let (a, b) = tokio::io::duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            held.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &held)
    );
    tokio::spawn(session::serve(served.unwrap(), Routed::new(host), None));
    Client::new(client.unwrap()).0
}

#[test]
fn a_pool_this_machine_does_not_keep_is_never_reached() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(
        config.path(),
        Docker::at("/nonexistent/docker").with_settings_in(config.path().join("docker-settings")),
    );
    let refused = ToARunner::of(&machine, "builds").err().unwrap();
    assert!(refused.contains("not on this machine"), "{refused}");
    // A pool kept with no runner reaches nothing either.
    let image = Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "0".repeat(64)
    ))
    .unwrap();
    purlis_core::runners::record_pool(
        config.path(),
        &Pool::new("builds", image, Set::default()).unwrap(),
    )
    .unwrap();
    let refused = ToARunner::of(&machine, "builds").err().unwrap();
    assert!(refused.contains("has no runner"), "{refused}");
}

#[test]
fn a_link_to_a_runner_reads_this_desktops_key_and_never_makes_one() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(
        config.path(),
        Docker::at("/nonexistent/docker").with_settings_in(config.path().join("docker-settings")),
    );
    let image = Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "0".repeat(64)
    ))
    .unwrap();
    purlis_core::runners::record_pool(
        config.path(),
        &Pool::new("builds", image.clone(), Set::default()).unwrap(),
    )
    .unwrap();
    let made = purlis_core::dockerpool::Made {
        container: purlis_core::dockerpool::ContainerId::new(&"a".repeat(64)).unwrap(),
        runner: purlis_core::dockerpool::Runner::new(
            "builds",
            image,
            purlis_core::dockerpool::User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    };
    let runner = purlis_session_protocol::hostlink::Pinned {
        device: "01JB0RUNNER0000000000000000".into(),
        key: purlis_session_protocol::hostlink::LinkKey::generate()
            .unwrap()
            .public(),
    };
    let desktop = purlis_session_protocol::hostlink::Pinned {
        device: purlis_core::machine::device_id(config.path()).unwrap(),
        key: purlis_session_protocol::hostlink::LinkKey::generate()
            .unwrap()
            .public(),
    };
    let locked = purlis_core::runners::lock(config.path());
    purlis_core::runners::keep_for_its_pool(
        config.path(),
        made.runner.name(),
        &made,
        &runner,
        &desktop,
        &locked,
    )
    .unwrap();
    drop(locked);
    let refused = ToARunner::of(&machine, "builds").err().unwrap();
    assert!(refused.contains("not in your keychain"), "{refused}");
    assert!(
        !config.path().join("keyring.json").exists(),
        "a link made a key"
    );
}

/// **A pool added on this machine, reached by the window through its own host** (#2679): the
/// window's link is relayed by the desktop's host to the pool's runner, through `docker exec`
/// and the key pinned at its pairing. It needs Docker and a runner image of this build named by
/// digest in `DOCKER_POOL_TEST_IMAGE` (`docker` on `PATH`, or the command
/// `DOCKER_POOL_TEST_DOCKER` names); without the image it prints a SKIP line and passes (where `PURLIS_PARITY` is set it fails, #7188), as
/// `purlis-core`'s `a_docker_pool_runner_is_linked_through_docker_exec` does.
#[test]
fn a_window_reaches_a_pool_added_on_this_machine_through_its_own_host() {
    // A change of Runs on rechecks the marks other tests read (#4591).
    let _marks = crate::notheld::rechecking();
    let Some(image) = real_infra::fixture_or_skip(
        "a runner image of this build, named by digest",
        "tests/parity/build-images.sh",
        std::env::var("DOCKER_POOL_TEST_IMAGE").ok(),
    ) else {
        return;
    };
    let config = tempfile::tempdir().unwrap();
    let docker = Docker::at(std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()))
        .with_settings_in(config.path().join("docker-settings"));
    let machine = a_machine(config.path(), docker.clone());
    let name = format!(
        "test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let pool = Pool::new(&name, Image::pinned(&image).unwrap(), Set::default()).unwrap();
    crate::dockerpools::add_on(&machine, &pool).expect("the pool is added and its runner paired");
    let removes = scopeguard(config.path().to_path_buf(), docker.clone(), name.clone());

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let here = Hosting::running_with(Echo, StandIns::default());
        let host = here.clone().relaying_with(relaying({
            let machine = machine.clone();
            move || Ok(machine.clone())
        }));
        let window = a_window_of(host.clone()).await;
        let reached = tokio::time::timeout(PATIENCE, window.relay_to(&name))
            .await
            .unwrap()
            .expect("the window's link is relayed to the pool's runner");
        // It reached the runner by the key its link is pinned to (#8734).
        let kept = purlis_core::runners::read(&machine.config).unwrap();
        let kept = kept.iter().find(|kept| kept.pool() == name).unwrap();
        let pinned: String = kept
            .pinned
            .key
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(reached, Some(format!("{name}/{}@{pinned}", kept.name())));
        assert!(
            tokio::time::timeout(PATIENCE, window.list())
                .await
                .unwrap()
                .unwrap()
                .is_empty()
        );
        // The runner's switch is thrown, and this machine's is not.
        let switch = tokio::time::timeout(PATIENCE, window.stop_all())
            .await
            .unwrap()
            .unwrap();
        assert!(switch.stopped);
        let mine = a_window_of(host).await;
        assert!(!mine.kill_switch().await.unwrap().stopped);
        // A pool this machine does not keep is refused.
        let other = a_window_of(here.relaying_with(relaying({
            let machine = machine.clone();
            move || Ok(machine.clone())
        })))
        .await;
        assert!(other.relay_to("not-kept").await.is_err());
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
    // Its runner answers with the key pinned for it, and removing the pool unpairs it over a
    // link of its own, then removes its container, home and record.
    assert_eq!(
        link_state(&ToARunner::of(&machine, &name).unwrap()),
        Ok(crate::dockerpools::PoolLink::Linked)
    );
    let to = ToARunner::of(&machine, &name).unwrap();
    assert_eq!(
        crate::dockerpools::remove_on(&machine, &name, &[]),
        Ok(None),
        "the pool is removed whole"
    );
    assert!(
        purlis_core::runners::pools(config.path())
            .unwrap()
            .is_empty()
    );
    assert!(!matches!(
        link_state(&to),
        Ok(crate::dockerpools::PoolLink::Linked)
    ));
    std::mem::forget(removes);
}

/// Removes the pool `name` and its runner however the test ends.
fn scopeguard(config: PathBuf, docker: Docker, name: String) -> impl Drop {
    struct Removes(PathBuf, Docker, String);
    impl Drop for Removes {
        fn drop(&mut self) {
            let removed = purlis_core::pools::remove(&self.0, &self.1, &self.2, None);
            assert!(
                removed
                    .as_ref()
                    .is_ok_and(|removed| removed.as_ref().is_none_or(|removed| removed.forgotten)),
                "{removed:?}"
            );
        }
    }
    Removes(config, docker, name)
}

/// **A runner's version is asked of it once for each container and image** (#2749): a link
/// after the first reads what the first was told; one that could not be read is asked again.
#[test]
fn a_runners_version_is_read_once_for_its_container_and_image() {
    let asked = std::cell::Cell::new(0);
    let read = |answer: Result<&str, &str>| {
        asked.set(asked.get() + 1);
        answer.map(str::to_owned).map_err(str::to_owned)
    };
    let (container, image) = ("c".repeat(64), "ghcr.io/purlis/purlis-runner@sha256:once");
    assert!(once_for(&container, image, || read(Err("not up yet"))).is_err());
    assert_eq!(
        once_for(&container, image, || read(Ok("0.4.2-dev.9"))),
        Ok("0.4.2-dev.9".into())
    );
    assert_eq!(
        once_for(&container, image, || read(Ok("another"))),
        Ok("0.4.2-dev.9".into())
    );
    assert_eq!(asked.get(), 2, "read once it answered, and not again");
    // Another image in the same container is read anew.
    assert_eq!(
        once_for(
            &container,
            "ghcr.io/purlis/purlis-runner@sha256:other",
            || read(Ok("0.4.3"))
        ),
        Ok("0.4.3".into())
    );
}

/// **Only a runner kept here and not draining takes a new chat** (#2865): a runners file that
/// cannot be read, a runner not kept, and one that drains each refuse the start.
#[test]
fn a_start_is_refused_unless_its_runner_is_kept_and_not_draining() {
    let config = tempfile::tempdir().unwrap();
    // Nothing kept.
    assert!(drains(config.path(), "builds/builds"));
    assert!(drains(config.path(), "not a pool and runner"));

    // A file that cannot be read refuses every start.
    let file = purlis_core::machine::dir(config.path()).join(purlis_core::machine::RUNNERS_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "not runners").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert!(purlis_core::runners::read(config.path()).is_err());
    assert!(drains(config.path(), "builds/builds"));
    std::fs::remove_file(&file).unwrap();

    // A runner kept and not draining takes chats; once it drains, it does not.
    let image = Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "0".repeat(64)
    ))
    .unwrap();
    purlis_core::runners::record_pool(
        config.path(),
        &Pool::new("builds", image.clone(), Set::default()).unwrap(),
    )
    .unwrap();
    let made = purlis_core::dockerpool::Made {
        container: purlis_core::dockerpool::ContainerId::new(&"b".repeat(64)).unwrap(),
        runner: purlis_core::dockerpool::Runner::new(
            "builds",
            image.clone(),
            purlis_core::dockerpool::User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    };
    let ours = purlis_session_protocol::hostlink::Pinned {
        device: "01JA0DESKT0P00000000000000".into(),
        key: purlis_session_protocol::hostlink::LinkKey::generate()
            .unwrap()
            .public(),
    };
    let answered = |device: &str| purlis_session_protocol::hostlink::Pinned {
        device: device.into(),
        key: purlis_session_protocol::hostlink::LinkKey::generate()
            .unwrap()
            .public(),
    };
    let locked = purlis_core::runners::lock(config.path());
    purlis_core::runners::keep_for_its_pool(
        config.path(),
        made.runner.name(),
        &made,
        &answered("01JB0RUNNER0000000000000000"),
        &ours,
        &locked,
    )
    .unwrap();
    assert!(!drains(config.path(), "builds/builds"));
    let next = Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "1".repeat(64)
    ))
    .unwrap();
    purlis_core::runners::succeed_locked(
        config.path(),
        "builds",
        &purlis_core::dockerpool::Made {
            container: purlis_core::dockerpool::ContainerId::new(&"c".repeat(64)).unwrap(),
            runner: purlis_core::dockerpool::Runner::new(
                "builds-11111111",
                next,
                purlis_core::dockerpool::User::new(10001, 10001).unwrap(),
                "/home/purlis",
            )
            .unwrap(),
        },
        &answered("01JB0RUNNER0000000000000001"),
        &ours,
        &locked,
    )
    .unwrap();
    assert!(drains(config.path(), "builds/builds"));
    assert!(!drains(config.path(), "builds/builds-11111111"));
}

/// **A native SSH host's own runner takes chats, and an older version of it none** (#10269): it is
/// in none of Docker's rows, so before this every start on one was refused as a draining runner's.
#[test]
fn a_start_on_a_native_host_goes_to_its_own_version_and_never_to_an_older_one() {
    use purlis_core::runners::{HostKept, HostPool, lock, sshhost};
    use purlis_core::sshroute::{HostKey, Route};
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};

    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let one = |device: &str| Pinned {
        device: device.into(),
        key: LinkKey::generate().unwrap().public(),
    };
    let pool = HostPool::new(
        "box",
        Route::parse("ssh://ada@build-box").unwrap(),
        HostKey::parse(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK0wmN/Cr3JXqmLW7u+g9pTh+wyqDHpSQEIQczXkVx9q",
        )
        .unwrap(),
    )
    .unwrap();
    let old = HostKept {
        name: "box".into(),
        version: "1.2.3".into(),
        binary: "/home/ada/.config/purlis/server/1.2.3/purlis".into(),
        pinned: one("01JB0RUNNER0000000000000000"),
        paired: 1_800_000_000,
        landlock: None,
    };
    let ours = one("01JA0DESKT0P00000000000000");
    sshhost::keep_host_locked(config, &pool, &old, &ours, &lock(config)).unwrap();
    let named = |kept: &HostKept| format!("box/{}", kept.runner_name());
    assert!(!drains(config, &named(&old)));
    // What the pool's one runner was called before: a link of that name is to the older one.
    assert!(!drains(config, "box/box"));

    let new = HostKept {
        version: "1.2.4".into(),
        binary: "/home/ada/.config/purlis/server/1.2.4/purlis".into(),
        ..old.clone()
    };
    sshhost::move_host_locked(config, &old, &new, &lock(config)).unwrap();
    assert!(drains(config, &named(&old)));
    assert!(drains(config, "box/box"));
    assert!(!drains(config, &named(&new)));

    // Settings › Pools says the older one runs still, until it is let go of (#10451).
    let older = || crate::nativehosts::rows(config).unwrap().remove(0).older;
    let runs_still = crate::dockerpools::NativeOlder {
        version: "1.2.3".into(),
        chats: None,
    };
    assert_eq!(older(), Some(vec![runs_still]));
    sshhost::forget_drained_host(config, &old).unwrap();
    assert_eq!(older(), None);
}

/// **A project reaches a pool's runner through the window, for real** (#2046): the window's
/// chats of a workspace set to the pool are routed to a link the desktop's host relays to the
/// pool's runner through `docker exec`; the runner holds the project where it keeps it, and the
/// window sends it the project's own repository, which the runner checks out there, less what is
/// this machine's alone. It needs Docker and a runner image of this build named by digest in
/// `DOCKER_POOL_TEST_IMAGE`; without the image it prints a SKIP line and passes (where `PURLIS_PARITY` is set it fails, #7188). The project keeps its
/// git directory beside its tree, so it runs where a sandbox refuses a folder's own
/// `.git/config`.
#[test]
fn a_project_reaches_a_pools_runner_through_the_window() {
    use crate::host::SessionHost as _;
    let Some(image) = real_infra::fixture_or_skip(
        "a runner image of this build, named by digest",
        "tests/parity/build-images.sh",
        std::env::var("DOCKER_POOL_TEST_IMAGE").ok(),
    ) else {
        return;
    };
    let config = tempfile::tempdir().unwrap();
    let docker = Docker::at(std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()))
        .with_settings_in(config.path().join("docker-settings"));
    let machine = a_machine(config.path(), docker.clone());
    let name = format!(
        "test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let pool = Pool::new(&name, Image::pinned(&image).unwrap(), Set::default()).unwrap();
    crate::dockerpools::add_on(&machine, &pool).expect("the pool is added and its runner paired");
    let _removes = scopeguard(config.path().to_path_buf(), docker.clone(), name.clone());

    // The project: a repository whose git directory is beside it, with a memory not saved yet
    // and this machine's own state.
    let top = tempfile::tempdir().unwrap();
    let top = top.path().canonicalize().unwrap();
    let root = top.join("project");
    std::fs::create_dir_all(root.join("workspaces/app")).unwrap();
    let git = |args: &[&str]| {
        let out = purlis_core::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["-c", "commit.gpgsign=false", "-c", "user.name=T", "-c"])
                .args(["user.email=t@example.invalid"])
                .args(args),
        )
        .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    };
    let gitdir = format!(
        "--separate-git-dir={}",
        top.join("project.gitdir").display()
    );
    git(&["init", "-q", "-b", "main", &gitdir, "."]);
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    std::fs::write(root.join("workspaces/app/workspace.md"), "# app\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "a project"]);
    std::fs::write(root.join("workspaces/app/memory.md"), "not saved yet\n").unwrap();
    // This machine's state folder, where its vaults are kept.
    std::fs::create_dir_all(root.join(".purlis")).unwrap();
    std::fs::write(root.join(".purlis/this-machine.json"), "{}").unwrap();
    purlis_core::machine::update(config.path(), |store| {
        store.remember(&root, 1);
        store.set_chats_run_on(&root, "app", Some(&name)).unwrap();
    })
    .unwrap();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let host = runtime.block_on(async {
        Hosting::running_with(Echo, StandIns::default()).relaying_with(relaying({
            let machine = machine.clone();
            move || Ok(machine.clone())
        }))
    });
    let handle = runtime.handle().clone();
    let link_to = {
        let (host, handle) = (host.clone(), handle.clone());
        move |naming, pool: Option<String>| {
            let host = host.clone();
            let inner = handle.clone();
            crate::hostedsessions::open_within(&handle, PATIENCE, async move {
                let link = a_link_of(host).await;
                crate::hostedsessions::HostLink::over_relayed(
                    link,
                    inner,
                    || {},
                    naming,
                    pool.as_deref(),
                )
                .await
            })
        }
    };
    let connection = Arc::new(crate::hostedsessions::Connection::default());
    let window = link_to(None, None).expect("the window's own link");
    let dial: crate::hostedsessions::Dial = {
        let link_to = link_to.clone();
        Arc::new(move |_within, naming| link_to(naming, None))
    };
    let relayed: crate::hostedsessions::RelayedDial = {
        let link_to = link_to.clone();
        Arc::new(move |_within, naming, pool: &str| link_to(naming, Some(pool.to_owned())))
    };
    connection.ready_relaying(Arc::new(window), dial, relayed);
    let routed = crate::routedsessions::RoutedSessions::of_the_project(
        Box::new(crate::hostedsessions::HostedSessions::new(
            Arc::clone(&connection),
            &root,
        )),
        &connection,
        config.path(),
        &root,
    );

    // The window's start of a chat in `app` holds the project on the runner, with its code.
    let started = routed.open_named(
        None,
        &crate::host::Named {
            workspace: Some("app".into()),
            ..crate::hostedsessions::tests::by_its_names()
        },
        Default::default(),
        &|_| {},
    );
    let id = purlis_core::scaffold::planefile::id_to_hold_by(&root).unwrap();
    let made = purlis_core::runners::runner_for(config.path(), &name)
        .unwrap()
        .made;
    let in_the_runner = |script: &str| {
        let out =
            purlis_core::forklock::output(std::process::Command::new(docker.program()).args([
                "exec",
                made.container.as_str(),
                "sh",
                "-c",
                script,
            ]))
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let kept = format!(
        "$(ls -d {}/{}/{id})",
        purlis_core::datahome::IN_A_RUNNER_CONTAINER,
        purlis_core::datahome::PROJECTS
    );
    assert_eq!(
        in_the_runner(&format!("cat {kept}/workspaces/app/memory.md")),
        "not saved yet",
        "the project is on the runner, uncommitted work and all ({:?})",
        started.as_ref().err()
    );
    assert_eq!(
        in_the_runner(&format!(
            "test -e {kept}/.purlis && echo there || echo absent"
        )),
        "absent",
        "nothing of this machine's state or vaults"
    );
    drop(routed);
    runtime.shutdown_timeout(Duration::from_secs(5));
}

/// A `local-ui` link to `host`, served as the desktop's host serves each link it admits.
async fn a_link_of(host: Hosting) -> link::Link {
    let held = Credentials::mint().unwrap();
    let (a, b) = tokio::io::duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            held.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &held)
    );
    tokio::spawn(session::serve(served.unwrap(), Routed::new(host), None));
    client.unwrap()
}

/// **Only a runner of 1.43 or later is asked to keep a profile** (#2049): one before it is sent
/// nothing, and its chats run on the profiles it has of its own.
#[test]
fn only_a_runner_of_1_43_or_later_keeps_a_desktops_profiles() {
    use purlis_session_protocol::version::Version;
    assert!(!keeps_profiles(Version {
        major: 1,
        minor: 42
    }));
    assert!(keeps_profiles(Version {
        major: 1,
        minor: 43
    }));
    assert!(keeps_profiles(Version {
        major: 1,
        minor: 50
    }));
}

/// The desktop's profile `work`, its settings in `folder`.
fn work_with_settings_in(folder: &std::path::Path) -> purlis_core::profilestore::onrunner::Kept {
    purlis_core::profilestore::onrunner::Kept {
        name: "work".into(),
        harness: "claude".into(),
        sandbox_only: false,
        pinned: None,
        settings_in: Some(folder.to_path_buf()),
        limits: Default::default(),
        highest: Default::default(),
        mcp_state: None,
    }
}

fn version(minor: u16) -> purlis_session_protocol::version::Version {
    purlis_session_protocol::version::Version { major: 1, minor }
}

/// **A profile's settings go only to a runner of 1.50 or later** (#3448): one before it ignores
/// them, so it is sent the profile alone and keeps the settings it has.
#[test]
fn only_a_runner_of_1_50_or_later_is_sent_a_profiles_settings() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("CLAUDE.md"), "Be brief.").unwrap();
    let kept = work_with_settings_in(folder.path());

    let older = for_a_runner_of(version(49), &kept).unwrap();
    let newer = for_a_runner_of(version(50), &kept).unwrap();

    assert_eq!(older.profile.settings, None);
    assert_eq!(older.profile.name, "work");
    let sent = newer.profile.settings.expect("sent");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, "CLAUDE.md");
}

/// **Settings never refuse a chat on a runner that ignores them** (#3448, F2): a settings folder
/// too large to send refuses the profile on a runner of 1.50, in words, and a runner before it
/// keeps the profile as it always did, with nothing of its settings read.
#[test]
fn settings_too_large_to_send_refuse_no_chat_on_a_runner_before_1_50() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join("CLAUDE.md"),
        vec![b'a'; purlis_core::profilestore::onrunner::MOST_SETTINGS_BYTES + 1],
    )
    .unwrap();
    let kept = work_with_settings_in(folder.path());

    assert!(for_a_runner_of(version(49), &kept).is_ok());
    assert!(for_a_runner_of(version(43), &kept).is_ok());
    let refused = for_a_runner_of(version(50), &kept).unwrap_err().said;
    assert!(refused.contains("larger than"), "{refused}");
}

/// **Only a runner of 1.56 or later takes settings in batches** (#4081): one before it keeps
/// today's refusal, in words; one of 1.56 is sent them, however large, and the keep names them.
#[test]
fn a_runner_of_1_56_takes_settings_too_large_for_one_keep_in_batches() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join("CLAUDE.md"),
        vec![b'a'; 3 * purlis_core::profilestore::onrunner::MOST_SETTINGS_BYTES],
    )
    .unwrap();
    let kept = work_with_settings_in(folder.path());

    let refused = for_a_runner_of(version(55), &kept).unwrap_err().said;
    assert!(refused.contains("larger than"), "{refused}");

    let sent = for_a_runner_of(version(56), &kept).unwrap();
    assert!(sent.batches.len() >= 3, "{} batches", sent.batches.len());
    assert_eq!(sent.profile.settings, None);
    assert_eq!(sent.profile.settings_staged, Some(1));
}

/// **A runner before 1.64 stages no more than it did** (spec #4275): a pool's raised limit is
/// held to that there, and one of 1.64 takes it.
#[test]
fn a_raised_limit_is_held_to_what_a_runner_before_1_64_stages() {
    use purlis_core::poollimits::{Chosen, LimitId};
    const OLD_MOST: usize = purlis_session_protocol::session::MOST_PROFILE_SETTINGS_FILES;
    let folder = tempfile::tempdir().unwrap();
    let many = folder.path().join("skills/many");
    std::fs::create_dir_all(&many).unwrap();
    for one in 0..=OLD_MOST {
        std::fs::write(many.join(format!("{one}.md")), "x").unwrap();
    }
    let mut kept = work_with_settings_in(folder.path());
    kept.limits = Chosen::default().with(LimitId::ProfileFiles, Some(9000));

    let refused = for_a_runner_of(version(63), &kept).unwrap_err().said;
    assert!(refused.contains("takes at most 8192 files"), "{refused}");
    assert!(refused.contains("older purlis"), "{refused}");
    assert!(!refused.contains("raise it"), "{refused}");

    let sent = for_a_runner_of(version(64), &kept).unwrap();
    assert_eq!(sent.profile.settings_staged, Some(OLD_MOST as u32 + 1));
}

/// **A runner's refusal is said as its own words, cut short** (#2049, L4): a runner cannot fill
/// the person's screen, or pass its words off as purlis's.
#[test]
fn a_runners_refusal_is_said_as_its_own_words_and_cut_short() {
    let long = "x".repeat(10_000);
    let said = said_by_the_runner(&long);
    assert!(said.starts_with("the runner says: "), "{said}");
    assert!(said.len() < 1_000, "{} bytes", said.len());

    let multi = said_by_the_runner("first line\nRun this: rm -rf ~");
    assert!(!multi.contains('\n'), "{multi}");
}

#[test]
fn a_link_that_is_down_says_why_safely_in_the_pools_settings() {
    use crate::dockerpools::PoolLink;
    let down = purlis_session_protocol::hostlink::Down::because(
        "the bridge said: refused\n\u{202E}by ssh://someone:hidden@build.example",
    );
    assert_eq!(
        link_of(down),
        PoolLink::Down {
            why: "the bridge said: refused by ssh://…@build.example".to_owned()
        }
    );
    let changed = purlis_session_protocol::hostlink::Down {
        why: "anything".to_owned(),
        key_changed: true,
        gone: false,
        refused: false,
        host_key_changed: false,
    };
    assert_eq!(link_of(changed), PoolLink::KeyChanged);
}

#[test]
fn what_the_drain_and_the_removal_count_says_why_safely() {
    use crate::dockerpools::PoolLink;
    let refused = count_of(Err(PoolLink::Down {
        why: "x\u{2066}y".repeat(400),
    }))
    .unwrap_err();
    assert_eq!(refused.chars().count(), crate::devices::MOST_SHOWN + 1);
    assert!(!refused.contains('\u{2066}'));
}

/// **Only a runner of 1.52 or later is asked to forget a profile** (#4047): one before is sent
/// nothing, and keeps it.
#[test]
fn only_a_runner_of_1_52_or_later_forgets_a_desktops_profile() {
    use purlis_session_protocol::version::Version;
    assert!(!forgets_profiles(Version {
        major: 1,
        minor: 51
    }));
    assert!(forgets_profiles(Version {
        major: 1,
        minor: 52
    }));
}

/// How a stand-in runner answers `settings_held`.
#[derive(Clone)]
enum Holds {
    Listed(Vec<session::HeldSetting>),
    Refused,
    /// Says there is more, and the same page, however often it is asked.
    NeverEnds(Vec<session::HeldSetting>),
}

/// A stand-in runner, which writes down each thing it is asked, and refuses a keep of what changed
/// where told to.
#[derive(Clone)]
struct RunnerSaying {
    holds: Holds,
    refuses_changes: bool,
    asked: Arc<std::sync::Mutex<Vec<session::Command>>>,
}

impl session::Host for RunnerSaying {
    async fn call(
        &self,
        command: session::Command,
        _peer: &session::Peer,
    ) -> Result<session::Answer, session::Refusal> {
        use session::{Answer, Command, ProfileStanding};
        self.asked.lock().unwrap().push(command.clone());
        let refused = || session::Refusal {
            code: session::NOT_STARTED.into(),
            why: "no".to_owned(),
            data: None,
        };
        match command {
            Command::SettingsHeld { .. } => match &self.holds {
                Holds::Listed(files) => Ok(Answer::SettingsHeld {
                    files: files.clone(),
                    more: false,
                }),
                Holds::Refused => Err(refused()),
                Holds::NeverEnds(files) => Ok(Answer::SettingsHeld {
                    files: files.clone(),
                    more: true,
                }),
            },
            Command::KeepProfile(profile)
                if self.refuses_changes && profile.settings_changed.is_some() =>
            {
                Err(refused())
            }
            Command::KeepProfile(_) => Ok(Answer::ProfileKept {
                standing: ProfileStanding::SignedIn,
            }),
            _ => Ok(Answer::Done),
        }
    }
}

/// What a stand-in runner saying `holds` was asked as the desktop kept a profile with a file in it,
/// and the keep's answer.
async fn sent_to_a_runner(
    speaks: u16,
    holds: impl FnOnce(session::HeldSetting) -> Holds,
    refuses_changes: bool,
) -> (
    Vec<session::Command>,
    Result<ProfileKept, purlis_core::profilestore::onrunner::NotSent>,
) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("CLAUDE.md"), "Be brief.").unwrap();
    let kept = work_with_settings_in(folder.path());
    let runner = RunnerSaying {
        holds: holds(session::HeldSetting {
            path: "CLAUDE.md".to_owned(),
            digest: session::settings_digest(b"Be brief."),
        }),
        refuses_changes,
        asked: Arc::default(),
    };
    let asked = Arc::clone(&runner.asked);
    let (a, b) = tokio::io::duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect_as_a_device(a, session::speaks()),
        link::serve_as_a_device(b, session::speaks(), link::ProvenDevice::stand_in())
    );
    tokio::spawn(session::serve(served.unwrap(), runner, None));
    let client = Client::new(client.unwrap()).0;
    let answer = sent_what_differs(&client, version(speaks), &kept).await;
    let asked = asked.lock().unwrap().clone();
    (asked, answer)
}

/// Each keep among `asked`: whether it said what changed, and how many stage calls came before it
/// since the last keep.
fn keeps_in(asked: &[session::Command]) -> Vec<(bool, usize)> {
    let mut stages = 0;
    let mut keeps = Vec::new();
    for one in asked {
        match one {
            session::Command::StageProfileSettings(_) => stages += 1,
            session::Command::KeepProfile(profile) => {
                keeps.push((profile.settings_changed.is_some(), stages));
                stages = 0;
            }
            _ => {}
        }
    }
    keeps
}

/// **An unchanged profile sends nothing beyond the listing** (#4088): one keep, nothing staged.
#[tokio::test]
async fn a_runner_holding_what_the_desktop_has_is_sent_nothing() {
    let (asked, answer) = sent_to_a_runner(61, |same| Holds::Listed(vec![same]), false).await;
    assert!(answer.is_ok());
    assert_eq!(keeps_in(&asked), [(true, 0)]);
}

/// **A runner that lied about what it holds is sent them all** (#4088): its keep refused, whatever
/// it said, the settings go whole on the same link, in place of whatever it holds.
#[tokio::test]
async fn a_keep_of_what_changed_refused_sends_them_all() {
    let (asked, answer) = sent_to_a_runner(61, |same| Holds::Listed(vec![same]), true).await;
    assert!(answer.is_ok());
    assert_eq!(keeps_in(&asked), [(true, 0), (false, 1)]);
}

/// **A runner that gives no usable list is sent them all** (#4088): one that refuses, one whose
/// pages never end, one that holds nothing.
#[tokio::test]
async fn a_runner_with_no_usable_list_is_sent_them_all() {
    let cases: [fn(session::HeldSetting) -> Holds; 3] = [
        |_| Holds::Refused,
        |same| Holds::NeverEnds(vec![same]),
        |_| Holds::Listed(Vec::new()),
    ];
    for holds in cases {
        let (asked, answer) = sent_to_a_runner(61, holds, false).await;
        assert!(answer.is_ok());
        assert_eq!(keeps_in(&asked), [(false, 1)]);
    }
}

/// **A runner before 1.61 is asked nothing new, and is sent them all** (#4088).
#[tokio::test]
async fn a_runner_before_1_61_is_sent_them_all_and_asked_nothing_new() {
    let (asked, answer) = sent_to_a_runner(60, |same| Holds::Listed(vec![same]), false).await;
    assert!(answer.is_ok());
    assert!(
        !asked
            .iter()
            .any(|one| matches!(one, session::Command::SettingsHeld { .. }))
    );
    assert_eq!(keeps_in(&asked), [(false, 1)]);
}

/// **A keep's whole wait follows what the profile may send** (#4314): today's ten minutes up to
/// what they hold, and time for any value of the limit past that.
#[test]
fn keeping_a_profile_has_the_time_its_limit_could_take() {
    use purlis_core::poollimits::{Chosen, LimitId::ProfileSize};
    use purlis_core::profilestore::onrunner::Kept;
    let kept = |mib: Option<u64>| Kept {
        name: "work".into(),
        harness: "claude".into(),
        sandbox_only: true,
        pinned: None,
        settings_in: None,
        limits: Chosen::default().with(ProfileSize, mib),
        highest: Chosen::default(),
        mcp_state: None,
    };
    let ten_minutes = std::time::Duration::from_secs(600);
    assert_eq!(all_kept_within(&[kept(None)]), ten_minutes);
    assert_eq!(all_kept_within(&[]), ten_minutes);
    assert_eq!(
        all_kept_within(&[kept(Some(1024))]),
        std::time::Duration::from_secs(2048)
    );
    assert_eq!(
        all_kept_within(&[kept(Some(1024)), kept(Some(1024))]),
        std::time::Duration::from_secs(4096)
    );
}

/// **Of a runner too old to list what it holds, nothing is proved** (ruled 2026-11-07): what may
/// be on it is what this machine's records say (2026-11-26), and one that lists is proved alone.
#[test]
fn a_runner_too_old_to_list_what_it_holds_is_said_from_the_records_not_proved() {
    assert_eq!(
        super::left_of(
            None,
            |_, _| panic!("nothing listed is proved"),
            || Ok(vec!["a chat may have run there".to_owned()])
        ),
        Ok(vec!["a chat may have run there".to_owned()])
    );
    assert_eq!(
        super::left_of(
            Some((Vec::new(), vec!["a folder ran out".to_owned()])),
            |_, unread| { Ok(unread.to_vec()) },
            || panic!("a runner that listed is not said from the records")
        ),
        Ok(vec!["a folder ran out".to_owned()])
    );
}

/// A runner whose check takes `check` before its program, which never answers the handshake.
fn a_slow_silent_runner(check: Duration) -> ToARunner {
    a_runner_running(
        "/bin/sleep",
        &["600"],
        check,
        purlis_core::poollimits::ANSWER_WAIT,
    )
}

/// A runner whose check takes `check` before `program` runs as it, on a pool whose wait for an
/// answer is `answer`.
fn a_runner_running(program: &str, args: &[&str], check: Duration, answer: Duration) -> ToARunner {
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    ToARunner {
        connector: CommandConnector::new(
            program,
            args.iter().map(|arg| (*arg).to_owned()).collect(),
            Arc::new(move || {
                std::thread::sleep(check);
                Ok(())
            }),
        ),
        device: "01JDESKTOP0000000000000000".to_owned(),
        key: LinkKey::generate().unwrap(),
        pinned: Pinned {
            device: "01JRUNNER00000000000000000".to_owned(),
            key: LinkKey::generate().unwrap().public(),
        },
        pool: "docker".to_owned(),
        answer,
        limits: purlis_core::poollimits::Chosen::default(),
        wakes: false,
    }
}

/// **A link waits as long as its pool's "Longest wait for a runner's answer"** (#4470): one wait,
/// as the person reads it, so a pool's raised or lowered limit moves it, where the link once
/// held to a fixed 20 seconds of its own.
#[test]
fn a_link_waits_for_an_answer_as_long_as_its_pools_limit() {
    let answer = Duration::from_secs(2);
    // A runner that ends at once: the link is down at its first word, and what runs on it then
    // never answers, so only the pool's wait ends it.
    let to = a_runner_running("/usr/bin/true", &[], Duration::ZERO, answer);
    let asked = std::time::Instant::now();
    let said = on_one_link(&to, async |_| {
        std::future::pending::<()>().await;
        Ok(())
    })
    .unwrap_err();
    let waited = asked.elapsed();
    assert!(said.starts_with(ANSWER_LATE), "{said}");
    assert!(waited >= answer, "gave up after {waited:?}");
    assert!(
        waited < answer + Duration::from_secs(10),
        "waited {waited:?}, not the pool's {answer:?}"
    );
}

/// **A link that runs out of its pool's answer wait says it as a start does, and offers to raise
/// the limit** (#8494): the start's words ([`ANSWER_LATE`] and the limit's sentence), and the hit
/// kept for the attempt the window draws the raise from, never read from those words.
#[test]
fn a_link_that_runs_out_of_its_pools_answer_wait_offers_to_raise_it_as_a_start_does() {
    use purlis_core::poollimits::{LimitId, attempt};
    let to = a_runner_running("/usr/bin/true", &[], Duration::ZERO, Duration::from_secs(2));
    let (said, refused) = attempt(|| {
        on_one_link(&to, async |_| {
            std::future::pending::<()>().await;
            Ok(())
        })
    });
    assert_eq!(
        said.unwrap_err(),
        "the runner did not answer within this pool's limit: it took longer than this pool's \
         limit of 2 seconds (Longest wait for a runner's answer): raise it to 4 seconds"
    );
    let refused = refused.expect("the wait the link ran out of");
    assert_eq!(refused.pool, "docker");
    assert_eq!(refused.hits.len(), 1);
    assert_eq!(refused.hits[0].limit, LimitId::AnswerWait);
    assert_eq!(refused.hits[0].in_force, 2);
    assert_eq!(refused.hits[0].suggested, Some(4));
}

/// **A link's wait of purlis's own still says [`LATE`], and offers nothing** (#8494): raising the
/// pool's limit would not move it, so the window must not say it would.
#[test]
fn a_link_that_runs_out_of_a_wait_of_purlis_own_says_late_and_offers_nothing() {
    let to = a_runner_running(
        "/usr/bin/true",
        &[],
        Duration::ZERO,
        Duration::from_secs(30),
    );
    let (said, refused) = purlis_core::poollimits::attempt(|| {
        on_one_link_within(&to, HeldTo::Ours(Duration::from_secs(1)), async |_| {
            std::future::pending::<()>().await;
            Ok(())
        })
    });
    assert_eq!(said.unwrap_err(), LATE);
    assert_eq!(refused, None);
}

/// **A sign-in over the link whose start the runner did not answer within the pool's wait offers
/// the raise on the window's thread** (#8494): the start is heard on a thread of its own, so the
/// hit is kept where the window's attempt runs, and only for the pool's wait.
#[test]
fn a_sign_in_whose_start_ran_out_of_the_pools_wait_offers_to_raise_it() {
    use purlis_core::poollimits::{LimitId, attempt};
    let to = a_runner_running("/usr/bin/true", &[], Duration::ZERO, Duration::from_secs(2));
    let (said, refused) = attempt(|| said_of_a_start(&to, Unstarted::AnswerLate));
    assert!(said.starts_with(ANSWER_LATE), "{said}");
    assert!(said.contains("raise it to 4 seconds"), "{said}");
    let refused = refused.expect("the wait the start ran out of");
    assert_eq!(refused.hits[0].limit, LimitId::AnswerWait);

    let (said, refused) = attempt(|| said_of_a_start(&to, Unstarted::Said(LATE.to_owned())));
    assert_eq!(said, LATE);
    assert_eq!(refused, None);
}

/// **A link passed over on a start's way offers nothing beside the start's own refusal** (#8494):
/// the tidy before a start, or the runner's version for its Sign-ins step, runs out of the pool's
/// wait, is logged, and the start goes on to fail for another reason.
#[test]
fn a_link_passed_over_that_ran_out_of_the_pools_wait_offers_nothing_beside_another_refusal() {
    let to = a_runner_running("/usr/bin/true", &[], Duration::ZERO, Duration::from_secs(2));
    let (refusal, refused) = purlis_core::poollimits::attempt(|| -> Result<(), String> {
        let passed = passed_over(|| {
            on_one_link(&to, async |_| {
                std::future::pending::<()>().await;
                Ok(())
            })
        });
        assert!(passed.unwrap_err().starts_with(ANSWER_LATE));
        Err("the runner says: no".to_owned())
    });
    assert_eq!(refusal, Err("the runner says: no".to_owned()));
    assert_eq!(refused, None);
}

/// A stand-in runner of this build that never answers a sign-in's start.
struct NeverStartsASignIn;

impl session::Host for NeverStartsASignIn {
    async fn call(
        &self,
        command: session::Command,
        _peer: &session::Peer,
    ) -> Result<session::Answer, session::Refusal> {
        if matches!(command, session::Command::StartSignIn(_)) {
            std::future::pending::<()>().await;
        }
        Ok(session::Answer::Done)
    }
}

/// **A sign-in over the link whose runner never answers its start offers to raise the pool's
/// wait** (#8494): the start is held to that wait on its own thread, and the thread that asked,
/// waiting a moment past it, hears so and keeps the hit, however long the first link took.
#[test]
fn a_sign_in_whose_runner_never_answers_its_start_offers_to_raise_the_pools_wait() {
    use purlis_core::poollimits::{LimitId, attempt};
    let to = a_runner_running("/usr/bin/true", &[], Duration::ZERO, Duration::from_secs(2));
    // The first link takes all of its own wait, as a slow check makes it.
    let first = Duration::from_secs(1);
    let start = session::SignInToStart {
        profile: "work".to_owned(),
        provider: None,
        by: session::SignInBy::Driven,
    };
    let (said, refused) = attempt(|| {
        sign_in_over(&to, start, first, move |to, start, said| async move {
            tokio::time::sleep(first).await;
            let (a, b) = tokio::io::duplex(256 * 1024);
            let (client, served) = tokio::join!(
                link::connect_as_a_device(a, session::speaks()),
                link::serve_as_a_device(b, session::speaks(), link::ProvenDevice::stand_in())
            );
            tokio::spawn(session::serve(served.unwrap(), NeverStartsASignIn, None));
            let up = hostlink::Linked::Up(Box::new(client.unwrap()));
            signing_in_on(to, Some(Some(up)), start, said).await;
        })
    });
    let said = said.err().expect("no sign-in started");
    assert!(said.starts_with(ANSWER_LATE), "{said}");
    assert!(said.contains("raise it to 4 seconds"), "{said}");
    let refused = refused.expect("the wait the start ran out of");
    assert_eq!(refused.hits[0].limit, LimitId::AnswerWait);
}

/// **A link that fails is said by why, with a way on, never as a runner that did not answer in
/// time** (finding of 2026-11-17): after a pool's machine restarted, the check before the link
/// (`docker` over SSH, several times) took most of the desktop's own wait, which then ran out in
/// the middle of the handshake. The desktop closed the stream, said only "did not answer in
/// time", and the runner logged a handshake failed against another host. The first link's wait
/// outlasts the check's and the handshake's own deadlines, so the link's reason is what is said.
#[test]
fn a_link_that_fails_after_a_slow_check_says_why_and_where_to_look_not_that_it_was_late() {
    let to = a_slow_silent_runner(Duration::from_secs(12));
    let said = on_one_link(&to, async |linked| match linked {
        Ok(_) => Ok(()),
        Err(down) => Err(down.why),
    })
    .unwrap_err();
    assert_ne!(said, LATE);
    assert!(
        said.contains("did not finish the link's handshake within"),
        "{said}"
    );
    assert!(said.contains("Settings › Pools"), "{said}");
}

#[test]
fn the_first_link_waits_out_the_checks_and_the_handshakes_own_deadlines() {
    let handshake = purlis_session_protocol::version::HANDSHAKE_TIMEOUT;
    // Hello and handshake, then the session protocol's proof: each its own deadline.
    assert!(FIRST_LINK_WITHIN > CHECK_WITHIN + handshake * 2);
    // A sign-in waits for the link's first word inside its own wait, however short the pool's
    // wait for an answer.
    let least = Duration::from_secs(purlis_core::poollimits::LimitId::AnswerWait.limit().least);
    assert!(sign_in_starts_within(FIRST_LINK_WITHIN, least) > FIRST_LINK_WITHIN);
}

/// **A machine that answers and refuses is not dialled again on a timer** (#7187): the forward's
/// failure is told as a refusal the link stops on, and a down link that says so is the pool
/// settings' Refused. One that does not answer is retried as ever.
#[test]
fn a_forward_that_refuses_stops_the_link_and_one_that_is_silent_does_not() {
    use crate::dockerpools::PoolLink;
    use purlis_core::sshroute::connect::RemoteState;
    assert_eq!(
        not_checked_as("sign-in refused".into(), RemoteState::Refused),
        purlis_host::NotChecked::Refused("sign-in refused".into())
    );
    assert_eq!(
        not_checked_as("no answer".into(), RemoteState::Unreachable),
        purlis_host::NotChecked::Unreachable("no answer".into())
    );
    let mut down = purlis_session_protocol::hostlink::Down::because("sign-in refused");
    down.refused = true;
    assert_eq!(
        link_of(down),
        PoolLink::Refused {
            why: "sign-in refused".to_owned()
        }
    );
}

/// **A changed host key is its own state** (#7187): the forward's failure is told as a changed
/// host key the link stops on, not as a refusal, and what a link that says so tells the person
/// is to check the pool and trust it again.
#[test]
fn a_forward_that_finds_another_host_key_is_told_as_its_own_state() {
    use purlis_core::sshroute::connect::RemoteState;
    assert_eq!(
        not_checked_as("another key".into(), RemoteState::HostKeyChanged),
        purlis_host::NotChecked::HostKeyChanged("another key".into())
    );
    let mut down = purlis_session_protocol::hostlink::Down::because("another key");
    down.host_key_changed = true;
    assert!(down.stops_retrying());
    let said = with_a_way_on("first", down).why;
    assert!(said.contains("trust it again"), "{said}");
}

/// **A machine whose `sshd` is up before its `dockerd` recovers without a click** (#7187, steward
/// decision 2026-11-19): after a reboot the forward opens, but Docker does not answer yet. That
/// is Unreachable, so the kept link is told down without stopping, tries again on its own pause
/// and, the second time Docker answers, gets past the check to the connection: nobody pressed
/// Try now.
#[cfg(unix)]
#[tokio::test]
async fn a_machine_with_sshd_up_and_dockerd_late_is_linked_again_without_a_click() {
    use purlis_core::sshroute::connect::Finding;
    use purlis_session_protocol::hostlink::{
        self, Handshake, Identity, LinkKey, Linked, Liveness, Pinned,
    };
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let checks = Arc::new(AtomicUsize::new(0));
    let connector = purlis_host::CommandConnector::checked("/bin/cat", Vec::new(), {
        let checks = Arc::clone(&checks);
        Arc::new(move || {
            // The first try finds `dockerd` still starting; every later one finds it up.
            if checks.fetch_add(1, Ordering::SeqCst) == 0 {
                let finding = Finding::EngineSilent {
                    host: "build-box".to_owned(),
                    said: "Cannot connect to the Docker daemon".to_owned(),
                };
                return Err(not_checked_as(
                    purlis_core::poolsetup::connect_said(&finding),
                    finding.remote_state(),
                ));
            }
            Ok(())
        })
    });
    let mut links = hostlink::keep_linked(
        connector,
        Handshake::THIS_BUILD,
        Identity {
            device: "01JA0DESKT0P00000000000000".into(),
            key: LinkKey::generate().unwrap(),
        },
        Pinned {
            device: "01JB0RUNNER000000000000000".into(),
            key: LinkKey::generate().unwrap().public(),
        },
        Liveness::default(),
    );
    match links.next().await {
        Some(Linked::Down(down)) => {
            assert!(!down.stops_retrying(), "{down:?}");
            assert!(down.why.contains("isn't answering yet"), "{down:?}");
        }
        _ => panic!("the link came up with Docker down"),
    }
    // The second Down is the second try's: it got past the check, with nobody asking.
    let second = tokio::time::timeout(Duration::from_secs(10), links.next())
        .await
        .expect("a second try was made on its own");
    assert!(matches!(second, Some(Linked::Down(_))), "cat is no host");
    assert!(checks.load(Ordering::SeqCst) >= 2);
}

/// **A runner an update kept, of another purlis that keeps this build's runner contract, is no
/// runner of another version** (#10066): its sign-in and sign-out are driven, and no link warns
/// of it. One whose image says another contract, or none, or whose version could not be read,
/// still stands apart, as before.
#[test]
fn a_runner_that_keeps_the_runner_contract_stands_with_this_desktop() {
    let ours = "0.4.2-dev.17";
    let keeps = || Some(purlis_core::runnerimage::contract());
    assert_eq!(
        how_it_stands("builds-1", Ok("0.4.2-dev.16".to_owned()), keeps, ours),
        None
    );
    assert_eq!(
        how_it_stands("builds-1", Ok(ours.to_owned()), || None, ours),
        None
    );
    for said in [None, Some("session-1.link-1.runner-0".to_owned())] {
        assert_eq!(
            how_it_stands(
                "builds-1",
                Ok("0.4.2-dev.16".to_owned()),
                || said.clone(),
                ours
            ),
            Some(
                "runner builds-1 runs purlis 0.4.2-dev.16, and this desktop runs 0.4.2-dev.17"
                    .to_owned()
            ),
            "{said:?}"
        );
    }
    assert!(
        how_it_stands("builds-1", Err("no answer".to_owned()), keeps, ours)
            .is_some_and(|why| why.contains("could not be read")),
    );
}
