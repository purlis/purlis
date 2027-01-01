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
const NEWER: &str = "1.2.4";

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
             case \" $* \" in *' -G '*) echo 'hostname 10.0.0.5'; echo 'port 22'\n\
             echo \"user ${{last%%@*}}\"\n\
             case $last in *@behind-*) echo \"proxyjump gate-${{last##*-}}\";; esac; exit 0;; esac\n\
             unset PURLIS_CONFIG_HOME CHARTER_CONFIG_HOME XDG_CONFIG_HOME\n\
             PATH={home}/bin:$PATH HOME={home} exec /bin/sh -c \"$last\"\n"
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

    /// [`Machine::adding_as`], where the pool is reached at `route`.
    fn adding_at(&self, name: &str, route: &str, runner: &Pinned) -> OnSshHost {
        let mut driver = self.adding_as(name, runner, 0);
        let (pool, _) = driver.adding.as_mut().unwrap();
        *pool = HostPool::new(name, Route::parse(route).unwrap(), a_host_key()).unwrap();
        driver
    }

    /// The same, where the kernel's Landlock is `abi` and `serve --install` prints `says`.
    fn adding_where(&self, runner: &Pinned, installs: i32, abi: i32, says: &str) -> OnSshHost {
        let pool = HostPool::new(
            "box",
            Route::parse("ssh://ada@build-box").unwrap(),
            a_host_key(),
        )
        .unwrap();
        self.through(OnSshHost::adding(
            self.here(),
            pool,
            self.asset(VERSION, runner, installs, abi, says),
        ))
    }

    /// The driver of pool `box`, which is kept.
    fn kept(&self) -> OnSshHost {
        self.through(OnSshHost::of(self.here(), "box"))
    }

    /// Moves pool `box` to `version`, whose purlis answers a pairing as `runner` and
    /// `serve --install` with the exit `installs`.
    fn moves_to(
        &self,
        version: &str,
        runner: &Pinned,
        installs: i32,
    ) -> Result<Option<Place>, Refused> {
        self.moves_to_where(version, runner, installs, purlis_linux_sandbox::MIN_ABI)
    }

    /// The same, where the kernel's Landlock is `abi`.
    fn moves_to_where(
        &self,
        version: &str,
        runner: &Pinned,
        installs: i32,
        abi: i32,
    ) -> Result<Option<Place>, Refused> {
        let asset = self.asset(version, runner, installs, abi, "");
        let to = Release::Purlis {
            version,
            asset: &asset,
        };
        self.kept().update(&to, &a_desktop())
    }

    /// A machine whose pool `box` runs [`VERSION`], and who it answers as.
    fn added() -> (Machine, Pinned) {
        let machine = Machine::new();
        let runner = a_desktop_named("01JB0RUNNER0000000000000000");
        machine.adding(&runner, 0).prepare(&a_desktop()).unwrap();
        (machine, runner)
    }

    /// Puts a `systemctl` there that prints `state` and exits with `exit`.
    fn its_manager_says(&self, state: &str, exit: i32) {
        let bin = self.far.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let at = bin.join("systemctl");
        std::fs::write(&at, format!("#!/bin/sh\necho {state}\nexit {exit}\n")).unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The purlis of `version`, a script that says what it is run with in `purlis.log`.
    fn asset(
        &self,
        version: &str,
        runner: &Pinned,
        installs: i32,
        abi: i32,
        says: &str,
    ) -> FindAsset {
        let version = version.to_owned();
        // `serve --install` leaves its unit's file whatever it exits, and `--remove` takes it away.
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> {}/purlis.log\n\
             units=\"$HOME/.config/systemd/user\"\ncase \"$*\" in\n\
             'bridge --pair --or-again') cat > /dev/null; \
             if [ -e \"$HOME/of-another\" ]; then echo 'paired with another desktop' >&2; exit 1; fi; \
             echo '{}';;\n\
             '_landlock') cat \"$HOME/abi\" 2>/dev/null || echo {abi};;\n\
             'bridge --forge-credential') cat > \"$HOME/asked\"; echo '[]';;\n\
             'serve --install'*) mkdir -p \"$units\"; : > \"$units/{unit}\"; echo '{says}'; \
             echo 'no user manager' >&2; exit {installs};;\n\
             'serve --remove') rm -f \"$units/{unit}\";;\nesac\n",
            self.far.path().display(),
            crate::runnerlink::to_line(runner),
            unit = unit_of(&version),
        );
        Arc::new(move |target| {
            let bytes = script.clone().into_bytes();
            Ok(Asset {
                verified: runnerinstall::tests::verified_for_a_test(&bytes, &version, target),
                bytes: Arc::new(bytes),
            })
        })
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
        "bridge --prune\nbridge --place-plugin\n_landlock\nbridge --pair --or-again\n\
         serve --install\n"
    );
}

/// **A sign-in the machine refuses is said with its way out, as Docker's setup says it, and nothing
/// is installed there**: only the sign-in and the contact that follows it are run.
#[test]
fn a_machine_that_refuses_the_sign_in_says_what_to_do_and_is_sent_nothing() {
    crate::unsteered!();
    let machine = Machine::new();
    let far = machine.far.path().display();
    // Refuses each sign-in, and shows the pinned key to a contact that signs in with nothing.
    let ssh = format!(
        "#!/bin/sh\nfor last; do :; done\nprintf '%s\\n' \"$last\" >> {far}/ssh.log\n\
         for a; do case $a in StrictHostKeyChecking=yes) exit 255;; UserKnownHostsFile=*)\n\
         f=$(printf %s \"$a\" | sed 's/^UserKnownHostsFile=\"//; s/\"$//');; esac; done\n\
         echo 'purlis-first-contact {}' > \"$f\"\nexit 255\n",
        a_host_key().spelled()
    );
    std::fs::write(machine.far.path().join("ssh"), ssh).unwrap();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    let why = machine
        .adding(&runner, 0)
        .prepare(&a_desktop())
        .unwrap_err()
        .to_string();
    assert!(why.contains("didn't accept your sign-in"), "{why}");
    assert!(why.contains("ssh-add"), "{why}");
    assert_eq!(machine.said_to("ssh.log"), "true\ntrue\n");
}

/// **Each sign-in of an add has the time a person needs to approve it.**
#[test]
fn each_sign_in_of_an_add_has_the_time_to_approve_it() {
    crate::unsteered!();
    let machine = Machine::new();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    let driver = machine.adding(&runner, 0);
    sshroute::RAN.take();
    driver.prepare(&a_desktop()).unwrap();
    let ran = sshroute::RAN.take();
    let signed_in: Vec<_> = ran
        .iter()
        .filter(|(args, _)| args.iter().any(|arg| arg == "StrictHostKeyChecking=yes"))
        .collect();
    assert!(signed_in.len() > 3, "{ran:?}");
    for (args, within) in signed_in {
        assert!(*within >= sshroute::SIGN_IN_WITHIN, "{within:?}: {args:?}");
    }
}

/// Ruling 10 on #7180 (#10268): a machine on an older kernel is added all the same. Its host is
/// told the version it was accepted at, and the pool keeps it, so it can say which rules are off.
#[test]
fn a_machine_on_an_older_kernel_is_added_and_its_host_told_its_landlock() {
    crate::unsteered!();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    for (abi, kept_at, told) in [
        (1, Some(Landlock::told(1)), "serve --install --landlock 1\n"),
        (5, Some(Landlock::told(5)), "serve --install --landlock 5\n"),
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
            "enable-linger ada`",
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
    // It is told before anything is installed or paired there again.
    assert_eq!(said.matches("bridge --pair").count(), 1, "{said}");
}

/// **One host key and one address don't make two pools one machine's account**: a second account of
/// the machine is a pool of its own, and so is a machine made from the same image that has the same
/// address behind another jump host. The same account through the same jump host is refused.
#[test]
fn another_account_or_the_same_address_behind_another_jump_host_is_a_pool_of_its_own() {
    crate::unsteered!();
    for (first, second, one_and_the_same) in [
        ("ssh://ada@build-box", "ssh://bob@build-box", false),
        ("ssh://ada@behind-a", "ssh://ada@behind-b", false),
        ("ssh://ada@build-box", "ssh://ada@behind-b", false),
        ("ssh://ada@behind-a", "ssh://ada@behind-a", true),
    ] {
        let machine = Machine::new();
        let desktop = a_desktop();
        machine
            .adding_at(
                "first",
                first,
                &a_desktop_named("01JB0RUNNER0000000000000000"),
            )
            .prepare(&desktop)
            .unwrap();
        // What answers there is another purlis: only what is known before it is asked can refuse.
        let added = machine
            .adding_at(
                "box",
                second,
                &a_desktop_named("01JB0RUNNER0000000000000001"),
            )
            .prepare(&desktop);
        match (one_and_the_same, added) {
            (false, Ok(())) => {}
            (true, Err(why)) => {
                assert!(why.to_string().contains("already pool first"), "{why}");
            }
            (_, added) => panic!("{first}, then {second}: {added:?}"),
        }
    }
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

/// #10265: another way to the machine is tried before it is kept, to the runner the pool pins.
#[test]
fn another_way_to_the_machine_is_linked_through_with_nothing_kept() {
    crate::unsteered!();
    let machine = Machine::new();
    let (desktop, runner) = (a_desktop(), a_desktop_named("01JB0RUNNER0000000000000000"));
    machine.adding(&runner, 0).prepare(&desktop).unwrap();
    let config = machine.config.path();
    let was = runners::host_pools(config).unwrap();
    let route = Route::parse("ssh://ada@10.0.0.7").unwrap();
    let moved = was[0].reached_by(route, a_host_key()).unwrap();
    let driver = machine.through(OnSshHost::of(machine.here(), "box").reached_as(moved));
    let place = driver.start(&a_new_chat(&desktop)).unwrap().place;
    let to = driver
        .attach(&place, Asleep::Leave, &desktop.device)
        .unwrap();
    assert_eq!(to.pinned, runner);
    assert!(
        to.args.iter().any(|arg| arg.contains("10.0.0.7")),
        "{:?}",
        to.args
    );
    assert!(!to.args.iter().any(|arg| arg.contains("build-box")));
    assert_eq!((to.check)(), Ok(()));
    assert_eq!(runners::host_pools(config).unwrap(), was);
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

#[test]
fn an_update_moves_new_chats_and_leaves_the_old_version_to_its_own() {
    crate::unsteered!();
    let (machine, runner) = Machine::added();
    let desktop = a_desktop();
    let before = machine.kept().start(&a_new_chat(&desktop)).unwrap().place;
    let to = machine.moves_to(NEWER, &runner, 0).unwrap().unwrap();

    let after = machine.kept().start(&a_new_chat(&desktop)).unwrap().place;
    assert_eq!(after, to, "new chats start on the new version");
    assert_ne!(after.reached(), before.reached(), "one key, two names");
    let bridge_of = |place: &Place| {
        let to = machine
            .kept()
            .attach(place, Asleep::Leave, &desktop.device)
            .unwrap();
        assert_eq!((to.check)(), Ok(()));
        to.args.last().unwrap().clone()
    };
    assert!(bridge_of(&after).contains("/server/1.2.4/purlis bridge"));
    assert!(bridge_of(&before).contains("/server/1.2.3/purlis bridge"));
    let (_, by_name) = super::super::reach(&machine.here(), &before.name()).unwrap();
    assert_eq!(by_name, before);
    let listed: Vec<Place> = machine
        .kept()
        .list()
        .unwrap()
        .into_iter()
        .map(|one| one.place)
        .collect();
    assert_eq!(listed, [after, before], "a stop reaches both");
    let said = machine.said_to("purlis.log");
    assert!(!said.contains("--remove"), "nothing was stopped: {said}");
}

/// #10268: an update reads the kernel again, so its host is told what the machine has now, and the
/// pool says that.
#[test]
fn an_update_tells_its_host_the_landlock_the_machine_has_by_then() {
    crate::unsteered!();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    for (added_at, by_then, kept_at, told) in [
        (
            3,
            3,
            Some(Landlock::told(3)),
            "serve --install --landlock 3\n",
        ),
        (3, 6, None, "serve --install\n"),
        (
            6,
            5,
            Some(Landlock::told(5)),
            "serve --install --landlock 5\n",
        ),
    ] {
        let machine = Machine::new();
        machine
            .adding_where(&runner, 0, added_at, "")
            .prepare(&a_desktop())
            .unwrap();
        machine
            .moves_to_where(NEWER, &runner, 0, by_then)
            .unwrap()
            .expect("it moved");
        let kept = runners::host_runners(machine.config.path())
            .unwrap()
            .remove(0);
        assert_eq!(kept.version, NEWER);
        assert_eq!(kept.landlock, kept_at, "from {added_at} to {by_then}");
        let said = machine.said_to("purlis.log");
        assert!(said.ends_with(told), "from {added_at} to {by_then}: {said}");
    }
}

/// #10424: a machine's kernel is updated by restarting it, which its links do not outlive. So the
/// link made after it reads the kernel again, and the pool stops saying the rules it has are off.
#[test]
fn a_link_made_after_its_kernel_was_updated_has_the_pool_say_the_rules_it_has_now() {
    crate::unsteered!();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    for (added_at, by_then, now) in [
        ("3", "6", 6),
        ("3", "8", 6),
        ("3", "5", 5),
        // Its host was told 5 and starts no chat below it, so what the pool says stays.
        ("5", "3", 5),
        ("3", "0", 3),
        ("3", "what", 3),
    ] {
        let told = added_at.parse().unwrap();
        let kept_at = Some(Landlock {
            told,
            now: Some(now),
        });
        let machine = Machine::new();
        machine
            .adding_where(&runner, 0, told, "")
            .prepare(&a_desktop())
            .unwrap();
        std::fs::write(machine.far.path().join("abi"), by_then).unwrap();
        let place = machine.kept().list().unwrap()[0].place.clone();
        let to = machine
            .kept()
            .attach(&place, Asleep::Leave, &a_desktop().device)
            .unwrap();
        let asked = |log: String| log.matches("_landlock").count();
        assert_eq!((to.check)(), Ok(()), "whatever its kernel is");
        // Beside the link, which never waits for it.
        for _ in 0..400 {
            let kept = runners::host_runners(machine.config.path()).unwrap();
            if asked(machine.said_to("purlis.log")) == 2 && kept[0].landlock == kept_at {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(asked(machine.said_to("purlis.log")), 2, "it was read again");
        // Read again here, so that what is kept is what a whole reading comes to.
        let _ = machine.kept().reads_its_kernel_again();
        let kept = runners::host_runners(machine.config.path()).unwrap();
        assert_eq!(kept[0].landlock, kept_at, "from {added_at} to {by_then}");
    }
}

/// Its host was told 3 and takes it still, so the pool may never go on saying that every rule is on.
#[test]
fn a_machine_that_starts_its_older_kernel_again_has_the_pool_say_its_rules_are_off_again() {
    crate::unsteered!();
    let runner = a_desktop_named("01JB0RUNNER0000000000000000");
    let machine = Machine::new();
    machine
        .adding_where(&runner, 0, 3, "")
        .prepare(&a_desktop())
        .unwrap();
    let off = |abi: &str| {
        std::fs::write(machine.far.path().join("abi"), abi).unwrap();
        machine.kept().reads_its_kernel_again().unwrap();
        runners::host_runners(machine.config.path()).unwrap()[0].rules_off()
    };
    let at_first = off("3").expect("rules are off");
    assert_eq!(off("6"), None);
    assert_eq!(off("3"), Some(at_first.clone()));
    assert_ne!(off("5"), Some(at_first.clone()));
    assert_eq!(off("3"), Some(at_first));

    // A look that fails says nothing of the kernel there now, so the last one is not gone on with.
    assert_eq!(off("6"), None);
    std::fs::write(machine.far.path().join("abi"), "what").unwrap();
    assert!(machine.kept().reads_its_kernel_again().is_err());
    let kept = runners::host_runners(machine.config.path()).unwrap();
    let said = kept[0].rules_off().expect("nothing says they are on");
    assert!(said.contains("could not read"), "{said}");
    assert_eq!(off("6"), None, "read again at the next link");
}

#[test]
fn a_machine_whose_kernel_has_every_rule_is_not_asked_again_as_it_is_linked() {
    crate::unsteered!();
    let (machine, _) = Machine::added();
    let place = machine.kept().list().unwrap()[0].place.clone();
    let to = machine
        .kept()
        .attach(&place, Asleep::Leave, &a_desktop().device)
        .unwrap();
    let before = machine.said_to("purlis.log");
    assert_eq!((to.check)(), Ok(()));
    machine.kept().reads_its_kernel_again().unwrap();
    assert_eq!(machine.said_to("purlis.log"), before);
}

#[test]
fn an_update_to_the_same_or_an_older_version_runs_nothing_there() {
    crate::unsteered!();
    let (machine, runner) = Machine::added();
    let before = machine.said_to("ssh.log");
    for version in [VERSION, "1.2.2", "1.2.3-dev.9"] {
        assert_eq!(machine.moves_to(version, &runner, 0).unwrap(), None);
    }
    assert_eq!(machine.said_to("ssh.log"), before);
}

#[test]
fn an_update_that_fails_leaves_the_pool_as_it_was_and_takes_back_only_its_own_service() {
    crate::unsteered!();
    let another = a_desktop_named("01JB0ANOTHER000000000000000");
    let refused: [(i32, Option<Pinned>, &str); 2] = [
        (1, None, "no user manager"),
        (0, Some(another), "another one"),
    ];
    for (installs, answers_as, why_not) in refused {
        let (machine, runner) = Machine::added();
        let kept = runners::host_runners(machine.config.path()).unwrap();
        let answers_as = answers_as.unwrap_or(runner);
        let why = machine
            .moves_to(NEWER, &answers_as, installs)
            .unwrap_err()
            .to_string();
        assert!(why.contains(why_not), "{why}");
        assert_eq!(runners::host_runners(machine.config.path()).unwrap(), kept);
        assert!(
            runners::host_draining(machine.config.path())
                .unwrap()
                .is_empty()
        );
        let units = machine.far.path().join(".config/systemd/user");
        assert!(units.join(unit_of(VERSION)).exists(), "the old one stays");
        assert!(!units.join(unit_of(NEWER)).exists(), "the new one is gone");
    }
}

#[test]
fn only_a_host_its_machine_says_is_stopped_has_stopped() {
    crate::unsteered!();
    let (machine, _) = Machine::added();
    let place = machine.kept().list().unwrap()[0].place.clone();
    for (state, stopped) in [
        ("active", false),
        // Between two starts, after a crash.
        ("activating", false),
        ("deactivating", false),
        ("inactive", true),
        ("failed", true),
    ] {
        machine.its_manager_says(state, 0);
        assert_eq!(machine.kept().stopped(&place).unwrap(), stopped, "{state}");
    }
    machine.its_manager_says("inactive", 1);
    assert!(machine.kept().stopped(&place).is_err(), "it did not say");
    // Its version was pruned, which its host's own end comes before.
    let (_, kept) = runners::host_runner_for(machine.config.path(), "box")
        .unwrap()
        .unwrap();
    std::fs::remove_file(kept.binary).unwrap();
    assert!(machine.kept().stopped(&place).unwrap());
}

#[test]
fn an_older_version_goes_with_its_service_once_it_has_no_chat_and_never_before() {
    crate::unsteered!();
    let (machine, runner) = Machine::added();
    machine.moves_to(NEWER, &runner, 0).unwrap();
    let config = machine.config.path();
    let old = runners::host_draining(config).unwrap().remove(0);
    let unit = |version| {
        let units = machine.far.path().join(".config/systemd/user");
        units.join(unit_of(version)).exists()
    };
    machine.its_manager_says("active", 0);
    assert!(!machine.kept().let_go(&old, |_| Ok(1)).unwrap());
    machine
        .kept()
        .let_go(&old, |_| Err("no answer".into()))
        .unwrap_err();
    assert_eq!(
        runners::host_draining(config).unwrap(),
        std::slice::from_ref(&old)
    );
    assert!(unit(VERSION), "one with a chat, or that is silent, stays");

    assert!(machine.kept().let_go(&old, |_| Ok(0)).unwrap());
    assert!(runners::host_draining(config).unwrap().is_empty());
    assert!(!unit(VERSION), "nothing starts it at the next boot");
    assert!(unit(NEWER), "the pool's own stays");
}

#[test]
fn a_stopped_older_version_goes_without_being_asked_and_the_pools_own_never_does() {
    crate::unsteered!();
    let (machine, runner) = Machine::added();
    machine.moves_to(NEWER, &runner, 0).unwrap();
    let config = machine.config.path();
    machine.its_manager_says("inactive", 0);
    let not_asked = |_: &Place| -> Result<u32, String> { panic!("a stopped host was asked") };
    let current = runners::host_runners(config).unwrap().remove(0);
    assert!(!machine.kept().let_go(&current, not_asked).unwrap());
    let old = runners::host_draining(config).unwrap().remove(0);
    assert!(machine.kept().let_go(&old, not_asked).unwrap());
    assert_eq!(runners::host_runners(config).unwrap(), [current]);
}

#[test]
fn taking_a_moved_pool_back_stops_every_version_of_it() {
    crate::unsteered!();
    let (machine, runner) = Machine::added();
    machine.moves_to(NEWER, &runner, 0).unwrap();
    machine.kept().take_back().unwrap();
    let units = machine.far.path().join(".config/systemd/user");
    for version in [VERSION, NEWER] {
        assert!(!units.join(unit_of(version)).exists(), "{version}");
    }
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
