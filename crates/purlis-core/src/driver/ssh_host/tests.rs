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
        Here::with_no_program(self.config.path())
    }

    fn through(&self, driver: OnSshHost) -> OnSshHost {
        driver.through(
            self.far.path().join("ssh"),
            self.far.path().join("settings"),
        )
    }

    /// The driver that adds pool `box`, whose purlis answers a pairing as `runner` and
    /// `serve --install` with the exit `installs`, on a kernel that can sandbox a chat.
    fn adding(&self, runner: &Pinned, installs: i32) -> OnSshHost {
        self.adding_where(runner, installs, purlis_linux_sandbox::MIN_ABI, "")
    }

    /// [`Machine::adding`], where the pool is named `name`.
    fn adding_as(&self, name: &str, runner: &Pinned, installs: i32) -> OnSshHost {
        let mut driver = self.adding(runner, installs);
        let (pool, _) = driver.adding.as_mut().unwrap();
        *pool = HostPool::new(name, pool.route().clone(), pool.host_key().clone()).unwrap();
        driver.pool = name.to_owned();
        driver
    }

    /// The same, where the kernel's Landlock is `abi` and `serve --install` prints `says`.
    fn adding_where(&self, runner: &Pinned, installs: i32, abi: i32, says: &str) -> OnSshHost {
        // `serve --install` leaves its unit's file whatever it exits, and `--remove` takes it away.
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> {}/purlis.log\n\
             units=\"$HOME/.config/systemd/user\"\ncase \"$*\" in\n\
             'bridge --pair --or-again') cat > /dev/null; \
             if [ -e \"$HOME/of-another\" ]; then echo 'paired with another desktop' >&2; exit 1; fi; \
             echo '{}';;\n\
             '_landlock') echo {abi};;\n\
             'bridge --forge-credential') cat > \"$HOME/asked\"; echo '[]';;\n\
             'serve --install'*) mkdir -p \"$units\"; : > \"$units/{unit}\"; echo '{says}'; \
             echo 'no user manager' >&2; exit {installs};;\n\
             'serve --remove') rm -f \"$units/{unit}\";;\nesac\n",
            self.far.path().display(),
            crate::runnerlink::to_line(runner),
            unit = unit_of(VERSION),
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
        "bridge --prune\n_landlock\nbridge --pair --or-again\nserve --install\n"
    );
}

/// Ruling 10 on #7180 (#10268): a machine on an older kernel is added all the same. Its host is
/// told the version it was accepted at, and the pool keeps it, so it can say which rules are off.
#[test]
fn a_machine_on_an_older_kernel_is_added_and_its_host_told_its_landlock() {
    crate::unsteered!();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    for (abi, kept_at, told) in [
        (1, Some(1), "serve --install --landlock 1\n"),
        (5, Some(5), "serve --install --landlock 5\n"),
        (6, None, "serve --install\n"),
        (8, None, "serve --install\n"),
    ] {
        let machine = Machine::new();
        machine
            .adding_where(&runner, 0, abi, "")
            .prepare(&a_desktop())
            .unwrap();
        let (_, kept) = runners::host_runner_for(machine.config.path(), "box")
            .unwrap()
            .unwrap();
        assert_eq!(kept.landlock, kept_at, "version {abi}");
        let said = machine.said_to("purlis.log");
        assert!(said.ends_with(told), "version {abi}: {said}");
    }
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
fn a_machine_whose_chats_would_end_at_a_sign_out_or_never_start_adds_no_pool() {
    crate::unsteered!();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    for (abi, says, why_not, last) in [
        (
            purlis_linux_sandbox::MIN_ABI,
            crate::runnerhost::STOPS_AT_SIGN_OUT,
            "enable-linger",
            "serve --remove\n",
        ),
        // Refused before a service is placed, so none is taken back.
        (0, "", "doesn't have Landlock", "_landlock\n"),
    ] {
        let machine = Machine::new();
        let why = machine
            .adding_where(&runner, 0, abi, says)
            .prepare(&a_desktop())
            .unwrap_err()
            .to_string();
        assert!(why.contains(why_not), "{why}");
        assert!(
            runners::host_pools(machine.config.path())
                .unwrap()
                .is_empty()
        );
        let said = machine.said_to("purlis.log");
        assert!(said.ends_with(last), "{said}");
    }
}

#[test]
fn an_add_that_fails_twice_takes_its_service_back_each_time() {
    crate::unsteered!();
    let machine = Machine::new();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    let desktop = a_desktop();
    for tries in 1..=2 {
        // The second finds the version installed already, and no service of it.
        machine.adding(&runner, 1).prepare(&desktop).unwrap_err();
        let said = machine.said_to("purlis.log");
        assert_eq!(said.matches("serve --remove").count(), tries, "{said}");
    }
}

#[test]
fn a_failed_add_leaves_the_service_that_was_there_before_it() {
    crate::unsteered!();
    let machine = Machine::new();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    let desktop = a_desktop();
    machine.adding(&runner, 0).prepare(&desktop).unwrap();
    let config = machine.config.path();
    runners::forget_pool_locked(config, "box", &runners::lock(config)).unwrap();
    // Another build of the same version: it is placed over the one that is there.
    let why = machine
        .adding(&runner, 1)
        .prepare(&desktop)
        .unwrap_err()
        .to_string();
    assert!(!machine.said_to("purlis.log").contains("serve --remove"));
    assert!(
        why.contains("no user manager") && why.contains("/server/1.2.3/purlis serve --remove"),
        "it says the service is there and what removes it: {why}"
    );
}

#[test]
fn an_add_refused_as_another_desktops_never_touches_that_desktops_service() {
    crate::unsteered!();
    let machine = Machine::new();
    std::fs::write(machine.far.path().join("of-another"), "").unwrap();
    let why = machine
        .adding(&a_desktop_named("01JB0RUNNER0000000000000000"), 0)
        .prepare(&a_desktop())
        .unwrap_err()
        .to_string();
    assert!(why.contains("another desktop"), "{why}");
    let said = machine.said_to("purlis.log");
    assert!(
        said.contains("bridge --pair") && !said.contains("serve"),
        "{said}"
    );
}

#[test]
fn a_machine_that_is_a_pool_already_keeps_its_service_when_added_under_another_name() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine
        .adding_as("first", &runner, 0)
        .prepare(&desktop)
        .unwrap();
    let why = machine
        .adding(&runner, 0)
        .prepare(&desktop)
        .unwrap_err()
        .to_string();
    assert!(why.contains("already pool first"), "{why}");
    let said = machine.said_to("purlis.log");
    assert_eq!(said.matches("serve --install").count(), 1, "{said}");
    assert!(!said.contains("serve --remove"), "{said}");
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

/// The token is on the command's standard input alone: what a machine runs is read there by every
/// other program of the account, and logged by some.
#[test]
fn a_forge_token_reaches_the_machine_on_standard_input_and_in_no_argument() {
    use crate::forge::hostroute::credential::{Ask, Given, HostRepo, Token};
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine.adding(&runner, 0).prepare(&desktop).unwrap();
    let driver = machine.through(OnSshHost::of(machine.here(), "box"));
    let token = format!("{}{}", "github_pat_", "a".repeat(82));

    let held = driver
        .forge_credential(&Ask::Set {
            given: Given {
                project: "01JGFJJZ000000000000000000".to_owned(),
                kind: "github".to_owned(),
                host: "github.com".to_owned(),
                token: Token::new(token.clone()),
                repos: vec![HostRepo {
                    path: "acme/app".to_owned(),
                    repo_id: 7,
                    default_branch: "main".to_owned(),
                    node_id: None,
                }],
            },
        })
        .unwrap();

    assert!(held.is_empty(), "what the machine said it holds");
    assert!(machine.said_to("asked").contains(&token));
    assert!(
        machine
            .said_to("purlis.log")
            .contains("bridge --forge-credential")
    );
    for log in ["ssh.log", "purlis.log"] {
        assert!(!machine.said_to(log).contains(&token), "{log}");
    }
}

#[test]
fn a_profile_is_signed_out_by_the_purlis_on_the_machine() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine.adding(&runner, 0).prepare(&desktop).unwrap();

    machine
        .through(OnSshHost::of(machine.here(), "box"))
        .sign_out("work")
        .unwrap();

    assert!(
        machine
            .said_to("purlis.log")
            .ends_with("profile sign-out work\n")
    );
}
