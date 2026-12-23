// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The machine here is this one under a home of its own: the `ssh` runs the command it is given,
//! as the far login shell would, so the probe, the install and the pairing are the real ones. The
//! purlis put there is a script that answers as `purlis` does.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use super::*;
use crate::runners::sshhost::tests::{a_desktop, a_host_key};
use crate::sshroute::Route;

const VERSION: &str = "1.2.3";

struct Machine {
    config: tempfile::TempDir,
    far: tempfile::TempDir,
}

impl Machine {
    fn new() -> Machine {
        let (config, far) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let home = far.path().display();
        let ssh = format!(
            "#!/bin/sh\nfor last; do :; done\nprintf '%s\\n' \"$*\" >> {home}/ssh.log\n\
             unset PURLIS_CONFIG_HOME CHARTER_CONFIG_HOME XDG_CONFIG_HOME\n\
             HOME={home} exec /bin/sh -c \"$last\"\n"
        );
        let at = far.path().join("ssh");
        std::fs::write(&at, ssh).unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
        Machine { config, far }
    }

    fn here(&self) -> Here {
        Here {
            config: self.config.path().to_path_buf(),
            docker: Arc::new(|| Err("no docker here".to_owned())),
            kubectl: Arc::new(|| Err("no kubectl here".to_owned())),
        }
    }

    fn through(&self, driver: OnSshHost) -> OnSshHost {
        driver.through(
            self.far.path().join("ssh"),
            self.far.path().join("settings"),
        )
    }

    /// The driver that adds pool `box`, whose purlis answers a pairing as `runner` and
    /// `serve --install` with the exit `installs`.
    fn adding(&self, runner: &Pinned, installs: i32) -> OnSshHost {
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> {}/purlis.log\ncase \"$*\" in\n\
             'bridge --pair') cat > /dev/null; echo '{}';;\n\
             'serve --install') echo 'no user manager' >&2; exit {installs};;\nesac\n",
            self.far.path().display(),
            crate::runnerlink::to_line(runner),
        );
        let pool = HostPool::new(
            "box",
            Route::parse("ssh://ada@build-box").unwrap(),
            a_host_key(),
        )
        .unwrap();
        self.through(OnSshHost::adding(
            self.here(),
            pool,
            Arc::new(move |target| {
                let bytes = script.clone().into_bytes();
                Ok(Asset {
                    verified: runnerinstall::tests::verified_for_a_test(&bytes, VERSION, target),
                    bytes: Arc::new(bytes),
                })
            }),
        ))
    }

    fn said_to(&self, log: &str) -> String {
        std::fs::read_to_string(self.far.path().join(log)).unwrap_or_default()
    }
}

fn a_new_chat(desktop: &Pinned) -> Starting<'_> {
    Starting::New {
        chat: "01JCHAT0000000000000000000",
        of: runners::FreshOf {
            plane: "/work/app".into(),
            workspace: "app".into(),
            root: None,
        },
        desktop,
    }
}

#[test]
fn a_machine_made_ready_runs_an_installed_paired_and_kept_host() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine.adding(&runner, 0).prepare(&desktop).unwrap();
    let (_, kept) = runners::host_runner_for(machine.config.path(), "box")
        .unwrap()
        .unwrap();
    assert_eq!(kept.pinned, runner);
    assert_eq!(kept.version, VERSION);
    assert!(Path::new(&kept.binary).is_file(), "{}", kept.binary);
    assert_eq!(
        machine.said_to("purlis.log"),
        "bridge --prune\nbridge --pair\nserve --install\n"
    );
}

#[test]
fn a_machine_already_made_ready_is_left_as_it_is() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    let driver = machine.adding(&runner, 0);
    driver.prepare(&desktop).unwrap();
    let before = machine.said_to("ssh.log");
    driver.prepare(&desktop).unwrap();
    assert_eq!(machine.said_to("ssh.log"), before, "nothing was run there");
}

#[test]
fn a_machine_that_keeps_no_host_adds_no_pool_and_its_service_is_taken_back() {
    crate::unsteered!();
    let machine = Machine::new();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    let why = machine
        .adding(&runner, 1)
        .prepare(&a_desktop())
        .unwrap_err()
        .to_string();
    assert!(why.contains("no user manager"), "{why}");
    assert!(
        runners::host_pools(machine.config.path())
            .unwrap()
            .is_empty()
    );
    assert!(
        machine.said_to("purlis.log").ends_with("serve --remove\n"),
        "{}",
        machine.said_to("purlis.log")
    );
}

#[test]
fn a_chat_is_reached_through_the_bridge_over_ssh_held_to_the_pinned_key() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine.adding(&runner, 0).prepare(&desktop).unwrap();
    let driver = machine.through(OnSshHost::of(machine.here(), "box"));
    let started = driver.start(&a_new_chat(&desktop)).unwrap();
    assert_eq!(started.place.chat, None, "the host is every chat's");
    let to = driver
        .attach(&started.place, Asleep::Wake, &desktop.device)
        .unwrap();
    assert_eq!(to.pinned, runner);
    let last = to.args.last().unwrap();
    assert!(last.contains("/server/1.2.3/purlis bridge"), "{last}");
    for option in ["StrictHostKeyChecking=yes", "HostKeyAlias=purlis-pool-box"] {
        assert!(to.args.iter().any(|arg| arg == option), "{:?}", to.args);
    }
    let known = to
        .args
        .iter()
        .find_map(|arg| arg.strip_prefix("UserKnownHostsFile="))
        .unwrap()
        .trim_matches('"')
        .to_owned();
    let run = (to.prepare)().unwrap();
    assert!(
        std::fs::read_to_string(&known)
            .unwrap()
            .contains(&a_host_key().spelled()),
        "the pinned key is there for the run"
    );
    drop(run);
    assert_eq!((to.check)(), Ok(()));
}

#[test]
fn a_link_to_a_pool_removed_since_is_refused_before_ssh_is_run() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine.adding(&runner, 0).prepare(&desktop).unwrap();
    let driver = machine.through(OnSshHost::of(machine.here(), "box"));
    let place = driver.start(&a_new_chat(&desktop)).unwrap().place;
    let to = driver
        .attach(&place, Asleep::Wake, &desktop.device)
        .unwrap();
    let config = machine.config.path();
    runners::forget_pool_locked(config, "box", &runners::lock(config)).unwrap();
    let before = machine.said_to("ssh.log");
    assert!(matches!((to.check)(), Err(NotChecked::Refused(_))));
    assert_eq!(machine.said_to("ssh.log"), before);
}

#[test]
fn a_native_host_is_reached_by_its_pools_name_and_listed_without_asking_it() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine.adding(&runner, 0).prepare(&desktop).unwrap();
    let (_, by_pool) = super::super::reach(&machine.here(), "box").unwrap();
    let (_, whole) = super::super::reach(&machine.here(), "box/box").unwrap();
    assert_eq!(by_pool, whole);
    assert!(super::super::reach(&machine.here(), "box/other").is_err());
    let drivers = super::super::every(&machine.here()).unwrap();
    assert_eq!(drivers.len(), 1);
    let listed = drivers[0].list().unwrap();
    assert_eq!(listed[0].place, by_pool);
    assert_eq!(listed[0].state, State::NotAsked);
}

fn a_desktop_named(device: &str) -> Pinned {
    Pinned {
        device: device.to_owned(),
        ..a_desktop()
    }
}
