// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use purlis_core::dockerpool::{ContainerId, Docker, Image, Made, Runner, User};
use purlis_core::runners::{self, Pool, Set};
use purlis_core::secrets::keyring::FileStore;
use purlis_session_protocol::hostlink::{LinkKey, Pinned};

use super::*;

const OLD: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const NEW: &str = "ghcr.io/purlis/purlis-runner@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// A machine in `config` whose `docker` removes whatever it is asked to, and logs it. Every
/// container it is asked of is still there: none was removed outside purlis (#4149). A home holds
/// what `conversations` says, and none where nothing wrote it. A copy of them to the pool's runner
/// ends with no answer, as one cut short does, while `cut-short` is there.
fn a_machine(config: &std::path::Path) -> Machine {
    let docker = config.join("docker");
    std::fs::write(
        &docker,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1 $2\" in 'container ls') \
             for a in \"$@\"; do case $a in id=*) echo \"${{a#id=}}\" ;; esac; done ;; \
             'run --rm') case \"$*\" in *' --version') echo 'purlis 0.5.1 (release profile)' ;; \
             *'-carry '*) [ -e '{cut_short}' ] || cat '{conversations}' 2>/dev/null \
             || echo 'conversations 0 0 0' ;; \
             *) cat '{conversations}' 2>/dev/null || echo 'conversations 0 0 0' ;; esac ;; \
             'info --format') case \"$*\" in *.ID*) echo engine-a ;; esac ;; esac\n\
             exit 0\n",
            config.join("log").display(),
            conversations = config.join("conversations").display(),
            cut_short = config.join("cut-short").display(),
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&docker, std::fs::Permissions::from_mode(0o755)).unwrap();
    Machine {
        config: config.to_path_buf(),
        docker: Docker::at(docker).with_settings_in(config.join("docker-settings")),
        keyring: Arc::new(FileStore::at(config.join("keyring.json"))),
    }
}

fn made(name: &str, image: &str, id: char) -> Made {
    Made {
        container: ContainerId::new(&id.to_string().repeat(64)).unwrap(),
        runner: Runner::new(
            name,
            Image::pinned(image).unwrap(),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    }
}

fn answers(device: &str) -> Pinned {
    Pinned {
        device: device.into(),
        key: LinkKey::generate().unwrap().public(),
    }
}

/// Pool `first`, its runner `first` draining beside `first-fedcba98`, of the new image.
fn a_pool_draining(machine: &Machine) {
    let ours = machine.desktop_made().unwrap().pinned();
    let config = &machine.config;
    runners::record_pool(
        config,
        &Pool::new("first", Image::pinned(OLD).unwrap(), Set::default()).unwrap(),
    )
    .unwrap();
    let locked = runners::lock(config);
    runners::keep_for_its_pool(
        config,
        "first",
        &made("first", OLD, 'a'),
        &answers("01JB0RUNNER0000000000000000"),
        &ours,
        &locked,
    )
    .unwrap();
    runners::succeed_locked(
        config,
        "first",
        &made("first-fedcba98", NEW, 'b'),
        &answers("01JB0RUNNER0000000000000001"),
        &ours,
        &locked,
    )
    .unwrap();
}

/// Whether docker was asked nothing but to look at a container, if anything.
fn only_looked(config: &std::path::Path) -> bool {
    std::fs::read_to_string(config.join("log"))
        .unwrap_or_default()
        .lines()
        .all(|line| line.starts_with("container inspect ") || line.starts_with("container ls "))
}

/// A runner that holds nothing a fetch does not bring.
fn nothing_held(_: &ToARunner) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

/// A runner too old to list what it holds: nothing of it is seeded, and nothing is linked.
fn lists_nothing(_: &ToARunner) -> Result<Option<crate::runnerlinks::Held>, String> {
    Ok(None)
}

fn names(machine: &Machine) -> Vec<String> {
    runners::read(&machine.config)
        .unwrap()
        .iter()
        .map(|kept| kept.name().to_owned())
        .collect()
}

/// **A draining runner goes only with its work fetched** (#5393): no chat is left on it, and until
/// the project's fetch has run it stays, however often it is looked at.
#[test]
fn a_draining_runner_with_no_chat_left_stays_until_its_work_is_fetched() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            7,
            purlis_core::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: Some("first".to_owned()),
                rest: Default::default(),
            },
        );
        store.leave_chat_on_pool(plane, 7);
    })
    .unwrap();

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(
        said.iter()
            .any(|line| line.contains("stays until its work is fetched")),
        "{said:?}"
    );
    assert!(
        only_looked(config.path()),
        "nothing of it is carried or removed"
    );

    purlis_core::machine::update(&machine.config, |store| {
        store.branches_fetched(plane, "first", "ide");
    })
    .unwrap();
    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
}

/// **A draining runner goes only once all it holds is here** (ruled 2026-11-07): its fetch ran,
/// and still it holds work of a project no folder here holds, so it stays, and the Pools group
/// says what. Once it holds nothing a fetch does not bring, it goes, and nothing is said.
#[test]
fn a_draining_runner_holding_work_no_fetch_brings_stays_and_the_pools_group_says_what() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let project = "01J9PRJCT00000000000000000";
    let holds_work = |_: &ToARunner| -> Result<Vec<String>, String> {
        Ok(vec![format!(
            "work of a project no folder on this machine holds, which the runner keeps as {project}"
        )])
    };

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &holds_work, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(
        said.iter().any(|line| line.contains("no fetch brings")),
        "{said:?}"
    );
    assert!(
        only_looked(config.path()),
        "nothing of it is carried or removed"
    );
    let left = left_on(&machine.config, "first");
    assert!(left.iter().any(|one| one.contains(project)), "{left:?}");

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    assert_eq!(left_on(&machine.config, "first"), Vec::<String>::new());
}

/// What a look found on a runner that then holds nothing more is said no more.
#[test]
fn a_draining_runner_that_lists_again_and_holds_nothing_goes_and_is_said_no_more() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    follow_and_drain(
        &machine,
        None,
        &|_| Ok(0),
        &|_| Err("down".into()),
        &lists_nothing,
    );
    assert_eq!(left_on(&machine.config, "first").len(), 1);

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    assert_eq!(left_on(&machine.config, "first"), Vec::<String>::new());
}

/// A draining runner that does not list what it holds may hold anything, so it stays, and the
/// Pools group says why.
#[test]
fn a_draining_runner_that_does_not_list_what_it_holds_stays() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);

    let said = follow_and_drain(
        &machine,
        None,
        &|_| Ok(0),
        &|_| Err("down".into()),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    let left = left_on(&machine.config, "first");
    assert!(
        left.iter()
            .any(|one| one.contains("did not list what it holds: down")),
        "{left:?}"
    );
    forget_waiting(&machine.config, "first");
    assert_eq!(
        left_on(&machine.config, "first"),
        Vec::<String>::new(),
        "a removed pool says nothing"
    );
}

/// **The Pools group names the project a draining runner waits on** (#5461): the one the drain
/// keeps it for, once, with when it was last opened and whether it is open now; none once its
/// fetch has run.
#[test]
fn the_pools_group_names_the_project_a_draining_runner_waits_on_until_its_fetch_runs() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let (plane, open) = (
        std::path::Path::new("/planes/a"),
        std::path::Path::new("/planes/b"),
    );
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(plane, 1_700_000_000);
        store.remember(open, 1_700_000_100);
        for (at, number) in [(plane, 7), (plane, 8), (open, 9)] {
            store.keep_chat_on_pool(
                at,
                number,
                purlis_core::machine::ChatOnPool {
                    pool: "first".to_owned(),
                    workspace: "ide".to_owned(),
                    runner: Some("first".to_owned()),
                    rest: Default::default(),
                },
            );
            store.leave_chat_on_pool(at, number);
        }
    })
    .unwrap();
    let older = runners::draining(&machine.config).unwrap();
    let owed =
        |open: &[std::path::PathBuf]| crate::dockerpools::owed_by(&machine.config, &older, open);

    let (said, why) = owed(&[open.to_path_buf()]);

    assert_eq!(why, None);
    let shown: Vec<_> = said
        .iter()
        .map(|one| {
            (
                one.name.as_str(),
                one.path.as_str(),
                one.opened,
                one.open_now,
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("b", "/planes/b", 1_700_000_100, true),
            ("a", "/planes/a", 1_700_000_000, false)
        ],
        "each project once, the open one marked"
    );

    purlis_core::machine::update(&machine.config, |store| {
        store.branches_fetched(plane, "first", "ide");
        store.branches_fetched(open, "first", "ide");
    })
    .unwrap();
    assert_eq!(owed(&[]), (vec![], None), "their fetches ran");
}

/// A chat kept on the pool's next runner has nothing on the draining one, so it does not hold it.
#[test]
fn a_chat_on_the_pools_next_runner_does_not_hold_a_draining_one_back() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            7,
            purlis_core::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: Some("first-fedcba98".to_owned()),
                rest: Default::default(),
            },
        );
    })
    .unwrap();

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
}

/// Pool `first`'s draining runner owes the fetch of workspace `ide` into `plane`.
fn work_owed_into(machine: &Machine, plane: &std::path::Path) {
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            7,
            purlis_core::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: Some("first".to_owned()),
                rest: Default::default(),
            },
        );
        store.leave_chat_on_pool(plane, 7);
    })
    .unwrap();
}

/// **A runner that stays for what it owes is not linked to** (slow new chats, 2026-11-26): what it
/// owes is read here, so a look that would keep it anyway asks it nothing, and makes no link
/// beside the new chats' own.
#[test]
fn a_draining_runner_that_owes_a_fetch_stays_without_a_link() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    work_owed_into(&machine, std::path::Path::new("/planes/a"));
    let asked = std::sync::atomic::AtomicU32::new(0);
    let counted = |_: &ToARunner| {
        asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(0)
    };
    let listed = |_: &ToARunner| -> Result<Vec<String>, String> {
        asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(Vec::new())
    };

    let said = follow_and_drain(&machine, None, &counted, &listed, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert_eq!(
        asked.load(std::sync::atomic::Ordering::Relaxed),
        0,
        "the runner was linked to: {said:?}"
    );
}

/// **What a runner owes is said once** (slow new chats, 2026-11-26): every look kept it for the
/// same fetch and said so again, 51 times a day. Said again only once what it waits on changes,
/// and the line says where no fetch here can bring it, as the folder is not on this machine.
#[test]
fn what_a_draining_runner_waits_on_is_said_once_and_a_folder_not_here_is_named_so() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let gone = config.path().join("not-here");
    work_owed_into(&machine, &gone);
    let owed_lines = |said: &[String]| -> Vec<String> {
        said.iter()
            .filter(|line| line.contains("stays until its work is fetched"))
            .cloned()
            .collect()
    };

    let first = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);
    let again = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    let first = owed_lines(&first);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].contains("not on this machine"), "{first:?}");
    assert_eq!(owed_lines(&again), Vec::<String>::new(), "said again");

    let here = config.path().join("here");
    std::fs::create_dir(&here).unwrap();
    work_owed_into(&machine, &here);
    let changed = owed_lines(&follow_and_drain(
        &machine,
        None,
        &|_| Ok(0),
        &nothing_held,
        &lists_nothing,
    ));
    assert_eq!(changed.len(), 1, "what it waits on changed: {changed:?}");
}

/// **A chat whose record can't say which runner it is on holds a draining runner only while that
/// runner runs a chat** (slow new chats, 2026-11-26): a restart's record of every chat it found
/// held every older runner of the pool for ever. The runner's own count is what says, so one that
/// runs a chat stays, and one that runs none goes, once it holds nothing a fetch does not bring.
#[test]
fn a_chat_of_unknown_runner_holds_a_draining_runner_only_while_one_runs_there() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            7,
            purlis_core::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: None,
                rest: Default::default(),
            },
        );
    })
    .unwrap();

    let said = follow_and_drain(&machine, None, &|_| Ok(1), &nothing_held, &lists_nothing);
    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &holds_a_stash, &lists_nothing);
    assert_eq!(
        names(&machine),
        ["first", "first-fedcba98"],
        "it holds work no fetch brings: {said:?}"
    );

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);
    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
}

/// **A runner too old to list what it holds stays for a chat whose record names no runner**
/// (review of the slow new chats fix, 2026-11-26): such a chat may have run and ended on it, in a
/// project whose window is closed, so nothing was fetched and no record says it is owed. Only a
/// runner that lists can say that chat's work is not on it.
#[test]
fn a_draining_runner_too_old_to_list_stays_for_a_chat_whose_record_names_no_runner() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            7,
            purlis_core::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: None,
                rest: Default::default(),
            },
        );
    })
    .unwrap();
    let too_old_to_list = |_: &ToARunner| {
        crate::runnerlinks::left_on_a_runner_that_cannot_list(&machine.config, "first")
    };

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &too_old_to_list, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    let left = left_by(&machine.config, "first", "first");
    assert!(
        left.iter().any(|one| one.contains("/planes/a")),
        "the Pools group names the project: {left:?}"
    );

    purlis_core::machine::update(&machine.config, |store| {
        store.forget_chat_on_pool(plane, 7);
    })
    .unwrap();
    let said = follow_and_drain(&machine, None, &|_| Ok(0), &too_old_to_list, &lists_nothing);
    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
}

/// **The chats a runner kept for what it owes waits on are not said from an older look**
/// (review of the slow new chats fix, 2026-11-26): it is not asked how many run there, so the
/// Pools group does not keep the count a look before found.
#[test]
fn a_runner_kept_for_what_it_owes_drops_the_chat_count_an_older_look_found() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    follow_and_drain(&machine, None, &|_| Ok(2), &nothing_held, &lists_nothing);
    assert_eq!(waiting_on(&machine.config, "first"), 2);

    work_owed_into(&machine, std::path::Path::new("/planes/a"));
    let said = follow_and_drain(&machine, None, &|_| Ok(2), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert_eq!(waiting_on(&machine.config, "first"), 0, "{said:?}");
}

/// **The window asks every draining runner of a pool whether it runs at once, not one after
/// another** (slow new chats, 2026-11-26): a restart's take-back, a fetch and a record's settling
/// each ask, and a slow or gone runner made the wait for each the sum of all of them.
#[test]
fn the_draining_runners_a_window_asks_are_checked_together() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let ours = machine.desktop_made().unwrap().pinned();
    let locked = runners::lock(&machine.config);
    for (at, id) in [(2, 'c'), (3, 'd')] {
        runners::succeed_locked(
            &machine.config,
            "first",
            &made(&format!("first-{at}"), NEW, id),
            &answers(&format!("01JB0RUNNER000000000000000{at}")),
            &ours,
            &locked,
        )
        .unwrap();
    }
    drop(locked);
    let slow = config.path().join("slow-docker");
    std::fs::write(
        &slow,
        "#!/bin/sh
case \"$1 $2\" in 'container inspect') sleep 1; \
         echo '[{\"State\":{\"Running\":true}}]' ;; esac\nexit 0\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
    let docker = Docker::at(slow).with_settings_in(config.path().join("docker-settings"));

    let began = std::time::Instant::now();
    let asked = crate::runnerlinks::draining_to_ask_on(&docker, &machine.config, "first");
    let took = began.elapsed();

    assert_eq!(asked.len(), 3, "{asked:?}");
    assert!(asked.iter().all(Result::is_ok), "{asked:?}");
    assert!(
        took < std::time::Duration::from_millis(2500),
        "three checks of a second each took {took:?}"
    );
}

#[test]
fn a_draining_runner_is_removed_once_no_chat_is_left_on_it_and_not_before() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    // Made since the mark (ruled 2026-11-08): its row keeps its engine and its home's making.
    runners::note_locked(
        &machine.config,
        "first",
        |kept| {
            kept.engine = Some("engine-a".to_owned());
            kept.home_created = Some("2026-11-08T00:00:00Z".to_owned());
        },
        &runners::lock(&machine.config),
    )
    .unwrap();

    // Chats still run on it: it stays, and the pool says how many it waits on.
    follow_and_drain(&machine, None, &|_| Ok(2), &nothing_held, &lists_nothing);
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert_eq!(waiting_on(&machine.config, "first"), 2);
    // Nor is a sign-in of it carried to the pool's runner while they run (#4055): a new chat
    // there asks to sign in, and one runner holds each sign-in.
    let log = std::fs::read_to_string(config.path().join("log")).unwrap_or_default();
    assert!(!log.contains("-copy "), "{log}");
    // It does not answer: not known to be idle, so it stays.
    let said = follow_and_drain(
        &machine,
        None,
        &|_| Err("down".into()),
        &nothing_held,
        &lists_nothing,
    );
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(
        said.iter()
            .any(|line| line.contains("stays until it answers")),
        "{said:?}"
    );

    // No chat is left: it is removed, its container and home with it, and the pool's own stays.
    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);
    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert!(
        said.iter().any(|line| line.contains("is removed")),
        "{said:?}"
    );
    assert_eq!(
        waiting_on(&machine.config, "first"),
        0,
        "a removed runner waits on nothing"
    );
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(
        log.contains(&format!(
            "container rm --force --volumes {}",
            "a".repeat(64)
        )),
        "{log}"
    );
    // Its sign-ins went to the pool's runner only now, with no chat left on it (#4055).
    let carried = log
        .find("--name purlis-runner-first-fedcba98-copy ")
        .expect(&log);
    assert!(
        carried < log.find("container rm --force --volumes").unwrap(),
        "{log}"
    );
}

/// The `docker` of the machine in `config` is now the engine `engine-a` and also holds `images`,
/// each a file named by its digest, and removes one by its digest unless `image-rm-fails` is there.
fn its_docker_holds(config: &std::path::Path, images: &[&str]) {
    let docker = config.join("docker");
    let at = config.display();
    let script = std::fs::read_to_string(&docker).unwrap().replacen(
        "\ncase ",
        &format!(
            "\nfor last in \"$@\"; do :; done\nimage='{at}'/image-${{last##*:}}\ncase \"$1 $2\" in\n\
             'info --format') case \"$*\" in *.ID*) echo engine-a ;; esac; exit 0 ;;\n\
             'image inspect') [ -f \"$image\" ] || exit 1; echo '[{{\"Size\":530000000}}]'; exit 0 ;;\n\
             'image rm') [ -f '{at}/image-rm-fails' ] && exit 1; rm \"$image\"; exit 0 ;;\nesac\ncase "
        ),
        1,
    );
    std::fs::write(&docker, script).unwrap();
    for image in images {
        std::fs::write(image_file(config, image), "").unwrap();
    }
}

/// Notes that both runners of [`a_pool_draining`] were made on [`its_docker_holds`]'s engine.
fn made_on_engine_a(machine: &Machine) {
    for runner in ["first", "first-fedcba98"] {
        runners::note_locked(
            &machine.config,
            runner,
            |kept| kept.engine = Some("engine-a".to_owned()),
            &runners::lock(&machine.config),
        )
        .unwrap();
    }
}

/// The file that says [`its_docker_holds`]'s Docker holds `image`.
fn image_file(config: &std::path::Path, image: &str) -> std::path::PathBuf {
    config.join(format!("image-{}", Image::pinned(image).unwrap().digest()))
}

/// **After an update the old image goes with the last runner of it, and the new one stays**
/// (#10755). A removal that fails is said, and the next look makes it.
#[test]
fn the_old_image_goes_once_its_older_runner_is_removed_and_the_new_one_stays() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    its_docker_holds(config.path(), &[OLD, NEW]);
    a_pool_draining(&machine);
    made_on_engine_a(&machine);
    let there = |image: &str| image_file(config.path(), image).exists();
    let look = |chats: u32| {
        follow_and_drain(
            &machine,
            None,
            &|_| Ok(chats),
            &nothing_held,
            &lists_nothing,
        )
    };

    look(1);
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(
        there(OLD) && there(NEW),
        "its older runner still runs on it"
    );

    std::fs::write(config.path().join("image-rm-fails"), "").unwrap();
    let said = look(0);
    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    assert!(
        said.iter()
            .any(|line| line.contains(OLD) && line.contains("was not removed")),
        "{said:?}"
    );
    assert!(there(OLD));

    std::fs::remove_file(config.path().join("image-rm-fails")).unwrap();
    let said = look(0);
    assert!(
        said.iter()
            .any(|line| line.contains(OLD) && line.contains("(530 MB) is removed")),
        "{said:?}"
    );
    assert!(!there(OLD) && there(NEW));
    assert!(look(0).is_empty(), "nothing is left to remove");
}

#[test]
fn a_pool_already_of_this_versions_image_or_of_a_teams_own_is_left_as_it_is() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let team = "registry.example/team/runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    runners::record_pool(
        &machine.config,
        &Pool::new("team", Image::pinned(team).unwrap(), Set::default()).unwrap(),
    )
    .unwrap();

    let said = follow_and_drain(
        &machine,
        Some(&Image::pinned(NEW).unwrap()),
        &|_| Ok(2),
        &nothing_held,
        &lists_nothing,
    );

    assert!(said.is_empty(), "{said:?}");
    // Asking whether a draining runner's container runs (#2051) is all docker was asked.
    assert!(
        only_looked(config.path()),
        "docker was asked to make something"
    );
}

/// **A release that names no runner image leaves every pool as it is** (#2880): the look notes
/// that none was named, and nothing is made or moved.
#[test]
fn a_release_with_no_runner_image_leaves_the_pools_where_they_are() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let before = runners::read(&machine.config).unwrap();
    let pools = runners::pools(&machine.config).unwrap();

    note_named(&Ok(Found::NoneNamed));
    assert_eq!(this_versions_image_named_as(Kind::Runner), Some(false));
    follow_and_drain(&machine, None, &|_| Ok(1), &nothing_held, &lists_nothing);

    assert_eq!(runners::read(&machine.config).unwrap(), before);
    assert_eq!(runners::pools(&machine.config).unwrap(), pools);
    // Asking whether a draining runner's container runs (#2051) is all docker was asked.
    assert!(
        only_looked(config.path()),
        "docker was asked to do something"
    );

    // A look that could not be made, or one of another version, notes nothing; one that found
    // this version's image notes it.
    note_named(&Err("offline".into()));
    assert_eq!(this_versions_image_named_as(Kind::Runner), Some(false));
    note_named(&Ok(Found::OtherVersion));
    assert_eq!(this_versions_image_named_as(Kind::Runner), Some(false));
    note_named(&Ok(Found::Named(Image::pinned(NEW).unwrap())));
    assert_eq!(this_versions_image_named_as(Kind::Runner), Some(true));
    note_named(&Ok(Found::OtherVersion));
    assert_eq!(this_versions_image_named_as(Kind::Runner), Some(true));
    // The image found is kept, for a new pool's Image box: it is not read again.
    assert_eq!(
        this_versions_image_noted_as(Kind::Runner),
        Some(Image::pinned(NEW).unwrap())
    );
}

/// **The Add a pool dialog is told which release's image it is offered** (the person's ruling
/// of 2026-10-30): this version's, a newer version's with the update to it waiting, or none;
/// and why where it was refused.
#[test]
fn the_dialog_is_told_which_releases_image_a_new_pool_is_offered() {
    use purlis_core::runnerimage::Offered;
    let image = Image::pinned(NEW).unwrap();
    assert_eq!(
        said(Ok(Offered::Ours(image.clone()))),
        Ok(RunnerImageOffered::Ours {
            image: NEW.to_owned()
        })
    );
    assert_eq!(
        said(Ok(Offered::Newer {
            image,
            version: "0.4.3".to_owned()
        })),
        Ok(RunnerImageOffered::Newer {
            image: NEW.to_owned(),
            version: "0.4.3".to_owned()
        })
    );
    assert_eq!(said(Ok(Offered::None)), Ok(RunnerImageOffered::NoneNamed));
    assert_eq!(said(Err("not signed".into())), Err("not signed".to_owned()));
}

/// **Only a manifest of this very version says its release has no runner image** (#2880): one
/// of another version, a desktop behind or ahead of its channel, says nothing of it.
#[test]
fn only_a_manifest_of_this_version_says_its_release_has_no_runner_image() {
    let ours = "0.4.2-dev.17";
    assert_eq!(found_in(None, "", ours), Ok(Found::OtherVersion));
    for other in ["0.4.2-dev.16", "0.4.2-dev.18", "0.4.3"] {
        assert_eq!(
            found_in(Some(&serde_json::json!({ "version": other })), "", ours),
            Ok(Found::OtherVersion),
            "{other}"
        );
    }
    assert_eq!(
        found_in(Some(&serde_json::json!({ "version": ours })), "", ours),
        Ok(Found::NoneNamed)
    );
}

/// A removed pool waits on nothing: what its draining runners waited on goes with it (#2865).
#[test]
fn a_removed_pools_waiting_chats_are_let_go_of() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    follow_and_drain(&machine, None, &|_| Ok(3), &nothing_held, &lists_nothing);
    assert_eq!(waiting_on(&machine.config, "first"), 3);

    forget_waiting(&machine.config, "first");
    assert_eq!(waiting_on(&machine.config, "first"), 0);
}

/// When every container [`a_machine_whose_runners_are_suspended`] says stopped did, and in seconds.
const STOPPED_AT: &str = "2026-11-01T00:00:00Z";
const STOPPED_AT_SECS: u64 = 1_793_491_200;

/// Notes that the runner `first` last stopped at `at` as its drain began.
fn drained_having_stopped_at(machine: &Machine, at: u64) {
    let locked = runners::lock(&machine.config);
    runners::note_locked(
        &machine.config,
        "first",
        |kept| kept.last_stop = Some(at),
        &locked,
    )
    .unwrap();
}

/// A machine in `config` whose `docker` says every container is stopped, as a suspended
/// runner's is, and removes whatever it is asked to.
fn a_machine_whose_runners_are_suspended(config: &std::path::Path) -> Machine {
    let machine = a_machine(config);
    std::fs::write(
        config.join("docker"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1 $2\" in\n  'container inspect') \
             echo '[{{\"State\":{{\"Running\":false,\"FinishedAt\":\"{STOPPED_AT}\"}}}}]' ;;\n\
             'container ls') for a in \"$@\"; do case $a in id=*) echo \"${{a#id=}}\" ;; esac; done ;;\n\
             'run --rm') cat '{conversations}' 2>/dev/null || echo 'conversations 0 0 0' ;;\n\
             esac\nexit 0\n",
            config.join("log").display(),
            conversations = config.join("conversations").display(),
        ),
    )
    .unwrap();
    machine
}

/// **A stopped draining runner whose home holds no conversation is woken, checked as a running
/// one and drained** (#10093, ruled 2026-12-21): `last_stop` says how it stood as its drain began.
/// Its home is read without starting it, and with nothing there for a stop to have ended, its
/// link wakes it, it is asked for chats and for work no fetch brings, and it goes with its home.
/// Seen red: one that had stopped before its drain stayed unchecked, and one that stopped during
/// it was held, each with its container and home, after every update.
fn a_stopped_runner_with_no_conversation_is_woken_and_drained(last_stop: Option<u64>) {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&machine);
    if let Some(at) = last_stop {
        drained_having_stopped_at(&machine, at);
    }
    let asked = std::cell::Cell::new(false);

    let said = follow_and_drain(
        &machine,
        None,
        &|to| {
            assert!(to.wakes(), "a stopped runner's link wakes it to be asked");
            Ok(0)
        },
        &|to| {
            assert!(to.wakes(), "a stopped runner's link wakes it to be asked");
            asked.set(true);
            Ok(Vec::new())
        },
        &lists_nothing,
    );

    assert!(asked.get(), "it is asked what it holds: {said:?}");
    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    assert!(
        said.iter().any(|one| one.contains("had no chat left")),
        "{said:?}"
    );
    assert_eq!(not_checked_on(&machine.config, "first"), []);
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(
        log.contains(&format!(
            "container rm --force --volumes {}",
            "a".repeat(64)
        )),
        "{log}"
    );
}

#[test]
fn a_runner_that_stopped_before_its_drain_began_is_woken_checked_and_drained() {
    a_stopped_runner_with_no_conversation_is_woken_and_drained(Some(STOPPED_AT_SECS));
}

#[test]
fn a_runner_that_stopped_during_its_drain_with_no_conversation_is_woken_and_drained() {
    a_stopped_runner_with_no_conversation_is_woken_and_drained(Some(0));
}

/// A row from before `last_stop` was noted is read the same way: only its home says what a stop
/// ended.
#[test]
fn a_draining_runner_found_stopped_with_nothing_noted_is_woken_and_drained() {
    a_stopped_runner_with_no_conversation_is_woken_and_drained(None);
}

/// **A stopped runner woken to be asked that still has a chat stays**, not held: its stop is now
/// one from before, so it is asked again at the next look while it runs, and a stop after this
/// holds it.
#[test]
fn a_woken_runner_that_still_has_a_chat_stays_and_is_asked_again() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&machine);
    drained_having_stopped_at(&machine, 0);

    let said = follow_and_drain(
        &machine,
        None,
        &|to| {
            assert!(to.wakes());
            Ok(1)
        },
        &|_| panic!("one with a chat is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert_eq!(waiting_on(&machine.config, "first"), 1);
    let kept = purlis_core::runners::named(config.path(), "first")
        .unwrap()
        .unwrap();
    assert!(!kept.held);
    assert_eq!(kept.last_stop, Some(STOPPED_AT_SECS));
}

/// **A stopped runner whose wake or answer fails stays, unchecked**, for the person to let go in
/// Devices, as before the wake.
fn a_stopped_runner_that_did_not_answer(machine: &Machine) {
    a_pool_draining(machine);
    drained_having_stopped_at(machine, STOPPED_AT_SECS);
    let said = follow_and_drain(
        machine,
        None,
        &|_| Err("its container refused its check".to_owned()),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );
    assert_eq!(names(machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(
        said.iter().any(|one| one.contains("not checked")),
        "{said:?}"
    );
    assert_eq!(
        not_checked_on(&machine.config, "first"),
        [("first".to_owned(), NotChecked::Stopped)]
    );
}

/// A machine in `config` whose `docker` says every container runs, last stopped at
/// [`STOPPED_AT`]: a runner that had stopped before its drain, started again by the person.
fn a_machine_whose_runners_were_started_again(config: &std::path::Path) -> Machine {
    let machine = a_machine(config);
    std::fs::write(
        config.join("docker"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1 $2\" in\n  'container inspect') \
             echo '[{{\"State\":{{\"Running\":true,\"FinishedAt\":\"{STOPPED_AT}\"}}}}]' ;;\n\
             'container ls') for a in \"$@\"; do case $a in id=*) echo \"${{a#id=}}\" ;; esac; done ;;\n\
             'run --rm') cat '{conversations}' 2>/dev/null || echo 'conversations 0 0 0' ;;\n\
             esac\nexit 0\n",
            config.join("log").display(),
            conversations = config.join("conversations").display(),
        ),
    )
    .unwrap();
    machine
}

/// **Started again, it is checked as any running one is**: asked what it holds, and, holding
/// nothing a fetch does not bring, it is no longer said to be unchecked and its drain goes on.
#[test]
fn a_runner_kept_unchecked_is_checked_once_it_runs_again() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_stopped_runner_that_did_not_answer(&machine);

    let again = a_machine_whose_runners_were_started_again(config.path());
    let asked = std::cell::Cell::new(false);
    let said = follow_and_drain(
        &again,
        None,
        &|_| Ok(0),
        &|_| {
            asked.set(true);
            Ok(Vec::new())
        },
        &lists_nothing,
    );

    assert!(asked.get(), "it is asked what it holds: {said:?}");
    assert!(
        !said.iter().any(|one| one.contains("not checked")),
        "{said:?}"
    );
    assert_eq!(left_on(&again.config, "first"), Vec::<String>::new());
    assert_eq!(not_checked_on(&again.config, "first"), []);
}

/// **One kept unchecked is let go without being woken**: nothing runs on a stopped container, and
/// what the person was shown is all that is known of it.
#[test]
fn a_stopped_runner_kept_unchecked_is_let_go_without_being_woken() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_stopped_runner_that_did_not_answer(&machine);

    let_go(
        &machine,
        "first",
        &[],
        &|_| panic!("a stopped runner runs no chat"),
        &|_| panic!("a stopped runner is not asked what it holds"),
    )
    .unwrap();

    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert_eq!(left_on(&machine.config, "first"), Vec::<String>::new());
    assert_eq!(not_checked_on(&machine.config, "first"), []);
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("start "), "{log}");
    assert!(
        log.contains(&format!(
            "container rm --force --volumes {}",
            "a".repeat(64)
        )),
        "{log}"
    );
}

/// **A runner that stopped during its drain keeps a home that holds a chat's conversation**: held
/// for the person, not woken and not asked, as before (#4633). A stopped runner is not an empty
/// one.
#[test]
fn a_runner_that_stopped_during_its_drain_keeps_a_home_that_holds_a_conversation() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&machine);
    drained_having_stopped_at(&machine, 0);
    std::fs::write(config.path().join("conversations"), "conversations 3 3 0\n").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("a stopped runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(said[0].contains("discarded in Devices"), "{said:?}");
    assert!(
        purlis_core::runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
    // Its home is read by a throwaway `run --rm` on a read-only mount; the runner and its home
    // are not removed.
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(log.contains("--name purlis-runner-first-read"), "{log}");
    assert!(!log.contains("container rm "), "{log}");
    assert!(!log.contains("volume rm "), "{log}");
}

/// **A link started it again, so it runs and lists no chat, and that says nothing**: what the stop
/// ended is not listed by the host that came after it, so it stays with its home.
#[test]
fn a_runner_a_link_started_again_during_its_drain_keeps_its_home() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    std::fs::write(
        config.path().join("docker"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1 $2\" in\n  'container inspect') \
             echo '[{{\"State\":{{\"Running\":true,\"FinishedAt\":\"{STOPPED_AT}\"}}}}]' ;;\n\
             esac\nexit 0\n",
            config.path().join("log").display()
        ),
    )
    .unwrap();
    a_pool_draining(&machine);
    drained_having_stopped_at(&machine, 0);

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("its answer says nothing"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
}

/// **A hold lasts**: a row with nothing noted, found stopped with a conversation in its home, is
/// held, and it stays held once a link has started it again and it answers no chat.
#[test]
fn a_held_runner_stays_held_once_it_runs_again() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 1 1 0\n").unwrap();
    follow_and_drain(
        &machine,
        None,
        &|_| panic!("a stopped runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    let again = a_machine(config.path());
    let said = follow_and_drain(
        &again,
        None,
        &|_| panic!("its answer says nothing"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&again), ["first", "first-fedcba98"], "{said:?}");
    assert!(said.is_empty(), "a hold is said once: {said:?}");
}

/// A runner that answered its unpairing cannot be asked, and takes no chat (#4146): the next
/// look removes what is left without asking it.
#[test]
fn an_unpaired_runner_is_removed_without_being_asked_again() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let locked = purlis_core::runners::lock(config.path());
    purlis_core::runners::note_locked(config.path(), "first", |kept| kept.unpaired = true, &locked)
        .unwrap();
    drop(locked);

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("it is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
}

/// A machine in `config` whose `docker` lists no container and still lists each runner's home,
/// unless `no-home` is there: removing a home fails while `volume-stays` is there.
fn a_machine_with_only_a_home_left(config: &std::path::Path) -> Machine {
    let machine = a_machine(config);
    std::fs::write(
        config.join("docker"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{log}'\ncase \"$1 $2\" in\n  'volume ls')              [ -e '{no_home}' ] || echo purlis-runner-first-home ;;\n  'volume rm')              [ -e '{stays}' ] && exit 1 ;;\n  'container inspect') echo 'no such container' >&2;              exit 1 ;;\nesac\nexit 0\n",
            log = config.join("log").display(),
            stays = config.join("volume-stays").display(),
            no_home = config.join("no-home").display(),
        ),
    )
    .unwrap();
    std::fs::write(config.join("volume-stays"), "").unwrap();
    machine
}

/// **A runner with only its home left is removed without being asked for its chats** (#4298), on
/// a row from before its engine was kept, which no engine's word says was removed. Nothing is
/// left to answer: before, each look said it "stays until it answers" and tried nothing.
#[test]
fn a_runner_with_only_its_home_left_is_only_removed() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_only_a_home_left(config.path());
    a_pool_draining(&machine);
    let locked = purlis_core::runners::lock(config.path());
    purlis_core::runners::note_locked(config.path(), "first", |kept| kept.carried = true, &locked)
        .unwrap();
    drop(locked);

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("nothing is left to ask"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert!(said[0].contains("is not all removed"), "{said:?}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    std::fs::remove_file(config.path().join("volume-stays")).unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("nothing is left to ask"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert!(said[0].contains("had no chat left"), "{said:?}");
    assert_eq!(names(&machine), ["first-fedcba98"]);
}

/// **A held runner with only its home left stays the person's**, though a carry had begun: a look
/// neither removes it nor says so again.
#[test]
fn a_held_runner_with_only_its_home_left_is_left_alone() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_only_a_home_left(config.path());
    a_pool_draining(&machine);
    let locked = purlis_core::runners::lock(config.path());
    purlis_core::runners::note_locked(
        config.path(),
        "first",
        |kept| {
            kept.carried = true;
            kept.held = true;
        },
        &locked,
    )
    .unwrap();
    drop(locked);
    std::fs::remove_file(config.path().join("volume-stays")).unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("it is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert!(said.is_empty(), "{said:?}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
}

/// **A Docker that lists neither its container nor its home may be another engine** (#4149): a row
/// with no engine kept stays, though its drain began, and what is on its engine is not orphaned.
#[test]
fn a_runner_whose_home_is_not_listed_either_is_not_removed_on_dockers_word() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_only_a_home_left(config.path());
    a_pool_draining(&machine);
    let locked = purlis_core::runners::lock(config.path());
    purlis_core::runners::note_locked(config.path(), "first", |kept| kept.carried = true, &locked)
        .unwrap();
    drop(locked);
    std::fs::write(config.path().join("no-home"), "").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| Err("down".into()),
        &nothing_held,
        &lists_nothing,
    );

    assert!(said[0].contains("stays until it answers"), "{said:?}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
}

/// A row no drain began on is not removed on Docker's word alone: without an engine kept, Docker
/// may reach another one, where its chats still run (#4149).
#[test]
fn a_runner_whose_drain_did_not_begin_is_still_asked_when_docker_lists_no_container() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_only_a_home_left(config.path());
    a_pool_draining(&machine);

    let said = follow_and_drain(
        &machine,
        None,
        &|_| Err("down".into()),
        &nothing_held,
        &lists_nothing,
    );

    assert!(said[0].contains("stays until it answers"), "{said:?}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
}

/// Carried from but not unpaired, it could still take a link, so each look still asks (#4146): a
/// chat there keeps it.
#[test]
fn a_runner_carried_from_but_not_unpaired_is_still_asked() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let locked = purlis_core::runners::lock(config.path());
    purlis_core::runners::note_locked(config.path(), "first", |kept| kept.carried = true, &locked)
        .unwrap();
    drop(locked);

    follow_and_drain(&machine, None, &|_| Ok(1), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
}

/// **An update's runner that had stopped before its drain, its home holding a chat's
/// conversation, is kept** (#4633, ruled 2026-11-02): not woken, not removed, and said once.
#[test]
fn a_runner_that_stopped_before_its_drain_keeps_a_home_that_holds_a_conversation() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&machine);
    drained_having_stopped_at(&machine, STOPPED_AT_SECS);
    std::fs::write(config.path().join("conversations"), "conversations 3 3 0\n").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("a suspended runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(said[0].contains("conversations"), "{said:?}");
    assert!(
        purlis_core::runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("start "), "{log}");
    assert!(
        follow_and_drain(
            &machine,
            None,
            &|_| panic!("not asked"),
            &|_| panic!("it is not asked what it holds"),
            &lists_nothing
        )
        .is_empty()
    );
}

/// **A home that could not be read keeps its runner as it is**, neither held nor removed, until a
/// look reads it.
#[test]
fn a_stopped_runner_whose_home_could_not_be_read_stays() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&machine);
    drained_having_stopped_at(&machine, STOPPED_AT_SECS);
    std::fs::write(config.path().join("conversations"), "").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("a suspended runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(said[0].contains("its home is read"), "{said:?}");
    assert!(
        !purlis_core::runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
}

/// **A runner that runs as its last chat ends keeps a home that holds a chat's conversation**
/// (#10737): its home is read as a stopped one's is, before its drain removes it, and it is held,
/// said once, and asked no more. The pool's runner is seeded with its code as it is held, since no
/// later look asks it.
#[test]
fn a_running_runner_whose_last_chat_ended_keeps_a_home_that_holds_a_conversation() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 3 3 0\n").unwrap();
    let listed = std::cell::Cell::new(0);
    let lists = |_: &ToARunner| {
        listed.set(listed.get() + 1);
        Ok(None)
    };

    let running = follow_and_drain(&machine, None, &|_| Ok(1), &nothing_held, &lists);
    assert!(running.is_empty(), "{running:?}");
    assert!(
        only_looked(config.path()),
        "its home is not read while a chat runs"
    );

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists);

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(said[0].contains("conversations"), "{said:?}");
    assert!(
        purlis_core::runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
    assert_eq!(waiting_on(&machine.config, "first"), 0);
    assert_eq!(listed.get(), 1, "its code is asked for as it is held");
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(log.contains("--name purlis-runner-first-read"), "{log}");
    assert!(!log.contains("container rm "), "{log}");
    assert!(!log.contains("volume rm "), "{log}");
    assert!(
        follow_and_drain(
            &machine,
            None,
            &|_| panic!("a held runner is not asked"),
            &|_| panic!("it is not asked what it holds"),
            &lists,
        )
        .is_empty(),
        "a hold is said once"
    );
}

/// **A running runner whose home can't be read stays** (#10737), neither held nor removed, and
/// nothing is seeded from it yet, until a look reads it.
#[test]
fn a_running_runner_whose_home_could_not_be_read_stays() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    std::fs::write(config.path().join("conversations"), "").unwrap();

    for _ in 0..2 {
        let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &|_| {
            panic!("nothing is seeded from a runner that only waits")
        });

        assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
        assert!(said[0].contains("its home is read"), "{said:?}");
        assert!(
            !purlis_core::runners::named(config.path(), "first")
                .unwrap()
                .unwrap()
                .held
        );
    }
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("container rm "), "{log}");
}

/// **Work no fetch brings is said before conversations are looked for** (#10737): a held runner
/// goes by Bring back, which names no such work, so it is not held while it has any. Let go of
/// with that work, it is held for its conversations instead, which its ask never named.
#[test]
fn a_kept_runner_that_holds_a_conversation_too_is_held_and_not_let_go() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 1 1 0\n").unwrap();
    let held = || {
        purlis_core::runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    };
    follow_and_drain(&machine, None, &|_| Ok(0), &holds_a_stash, &lists_nothing);
    assert!(!held());
    assert_eq!(left_by(&machine.config, "first", "first").len(), 1);

    let refused = let_go(
        &machine,
        "first",
        &shown_of_a_stash(),
        &|_| Ok(0),
        &holds_a_stash,
    )
    .unwrap_err();

    assert!(refused.contains("conversations"), "{refused}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(held());
    assert_eq!(
        left_by(&machine.config, "first", "first"),
        Vec::<String>::new(),
        "it is said as a held one"
    );
}

/// A machine in `config` whose `docker` reaches engine `engine-a`, lists no container, and still
/// lists each runner's home, made at [`HOME_MADE`], holding what `conversations` says.
fn a_machine_whose_draining_runner_was_pruned(config: &std::path::Path) -> Machine {
    let machine = a_machine(config);
    std::fs::write(
        config.join("docker"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{log}'\ncase \"$1 $2\" in\n  \
             'volume ls') echo purlis-runner-first-home ;;\n  \
             'volume inspect') echo '[{{\"CreatedAt\":\"{HOME_MADE}\"}}]' ;;\n  \
             'info --format') echo engine-a ;;\n  \
             'run --rm') case \"$*\" in *' --version') echo 'purlis 0.5.1 (release profile)' ;; \
             *) cat '{conversations}' ;; esac ;;\n  \
             'container inspect') echo 'no such container' >&2; exit 1 ;;\n\
             esac\nexit 0\n",
            log = config.join("log").display(),
            conversations = config.join("conversations").display(),
        ),
    )
    .unwrap();
    machine
}

const HOME_MADE: &str = "2026-10-01T00:00:00Z";

/// Pool `first` draining its runner `first`, made on `engine-a` with its home made at
/// [`HOME_MADE`], whose container was then removed outside purlis.
fn a_pool_draining_a_pruned_runner(machine: &Machine) {
    a_pool_draining(machine);
    let locked = purlis_core::runners::lock(&machine.config);
    purlis_core::runners::note_locked(
        &machine.config,
        "first",
        |kept| {
            kept.engine = Some("engine-a".into());
            kept.home_created = Some(HOME_MADE.into());
        },
        &locked,
    )
    .unwrap();
}

/// **A draining runner not yet held, its container removed outside purlis, is kept where its home
/// holds a conversation** (#4168, #4633): the same rule as after an update.
#[test]
fn a_pruned_draining_runner_keeps_a_home_that_holds_a_conversation() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_draining_runner_was_pruned(config.path());
    a_pool_draining_a_pruned_runner(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 1 1 0\n").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("a pruned runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(said[0].contains("conversations"), "{said:?}");
    assert!(
        purlis_core::runners::named(config.path(), "first")
            .unwrap()
            .unwrap()
            .held
    );
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("volume rm"), "{log}");
}

/// **One whose home holds no conversation stays, unchecked, while its home is there** (ruled
/// 2026-11-07): what its chats left in it cannot be listed with no container to ask, so it is not
/// removed, and the Pools group says why. Seen red: before, it was forgotten and its home removed.
#[test]
fn a_pruned_draining_runner_whose_home_holds_no_conversation_stays_unchecked() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_draining_runner_was_pruned(config.path());
    a_pool_draining_a_pruned_runner(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 0 0 0\n").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("a pruned runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(said[0].contains("not checked"), "{said:?}");
    assert_eq!(
        not_checked_on(&machine.config, "first"),
        [("first".to_owned(), NotChecked::HomeOnly)]
    );
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("volume rm"), "{log}");
}

/// **One whose conversations are all carried still waits for the person** (#10831, ADR 0089): its
/// home may hold work no fetch brought, which nothing can list with no container to ask, and what
/// cannot be read is kept.
#[test]
fn a_pruned_draining_runner_whose_conversations_are_all_carried_stays_unchecked() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_draining_runner_was_pruned(config.path());
    a_pool_draining_a_pruned_runner(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 3 0 0\n").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("a pruned runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(log.contains("--name purlis-runner-first-carry"), "{log}");
    assert!(!first_is_held(config.path()), "{said:?}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert_eq!(
        not_checked_on(&machine.config, "first"),
        [("first".to_owned(), NotChecked::HomeOnly)]
    );
    assert!(!log.contains("volume rm"), "{log}");
}

/// **Let go, its home goes as a pruned runner's does** (#4168): forgotten, what is left removed.
#[test]
fn a_pruned_draining_runner_kept_unchecked_is_forgotten_once_let_go() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_draining_runner_was_pruned(config.path());
    a_pool_draining_a_pruned_runner(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 0 0 0\n").unwrap();
    follow_and_drain(
        &machine,
        None,
        &|_| panic!("a pruned runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    let_go(
        &machine,
        "first",
        &[],
        &|_| panic!("a pruned runner runs no chat"),
        &|_| panic!("a pruned runner is not asked what it holds"),
    )
    .unwrap();

    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert_eq!(left_on(&machine.config, "first"), Vec::<String>::new());
    assert_eq!(not_checked_on(&machine.config, "first"), []);
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(log.contains("volume rm"), "{log}");
}

/// **One with nothing of it left goes as before** (#4168): forgotten, with nothing to check.
#[test]
fn a_pruned_draining_runner_whose_home_is_gone_too_is_forgotten() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_draining_runner_was_pruned(config.path());
    let docker = std::fs::read_to_string(config.path().join("docker"))
        .unwrap()
        .replace("echo purlis-runner-first-home", "true");
    std::fs::write(config.path().join("docker"), docker).unwrap();
    a_pool_draining_a_pruned_runner(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 0 0 0\n").unwrap();

    let said = follow_and_drain(
        &machine,
        None,
        &|_| panic!("a pruned runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &lists_nothing,
    );

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    assert!(said[0].contains("removed outside purlis"), "{said:?}");
}

/// What a runner that holds a stash of the project's own repository says of it.
fn holds_a_stash_said() -> Vec<String> {
    vec![
        "in project ide, the project's own repository on the runner holds 1 stashed change \
         (refs/stash), which Fetch again does not bring back"
            .to_owned(),
    ]
}

/// A runner that holds a stash of the project's own repository no fetch brings.
fn holds_a_stash(_: &ToARunner) -> Result<Vec<String>, String> {
    Ok(holds_a_stash_said())
}

/// What Devices showed of a runner that holds a stash, as the person confirmed it.
fn shown_of_a_stash() -> Vec<String> {
    holds_a_stash_said()
        .iter()
        .map(|one| crate::devices::shown_safely(one))
        .collect()
}

/// **Let it go frees the runner the check kept, and only it** (ruled 2026-11-07): the person
/// pressed it in Devices, so the runner is removed with what it holds, and the pool keeps its
/// runner now.
#[test]
fn a_runner_kept_for_work_left_on_it_goes_when_the_person_lets_it_go_and_the_pool_stays() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    follow_and_drain(&machine, None, &|_| Ok(0), &holds_a_stash, &lists_nothing);
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert_eq!(left_by(&machine.config, "first", "first").len(), 1);

    let_go(
        &machine,
        "first",
        &shown_of_a_stash(),
        &|_| Ok(0),
        &holds_a_stash,
    )
    .unwrap();

    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert_eq!(
        runners::pools(&machine.config)
            .unwrap()
            .iter()
            .map(|pool| pool.name().to_owned())
            .collect::<Vec<_>>(),
        ["first"],
        "the pool stays"
    );
    assert_eq!(
        left_by(&machine.config, "first", "first"),
        Vec::<String>::new()
    );
    assert_eq!(left_on(&machine.config, "first"), Vec::<String>::new());
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(
        log.contains(&format!(
            "container rm --force --volumes {}",
            "a".repeat(64)
        )),
        "{log}"
    );
    assert!(
        !log.contains(&format!(
            "container rm --force --volumes {}",
            "b".repeat(64)
        )),
        "the pool's runner now is untouched: {log}"
    );
}

/// **Only a runner the check kept is let go**: one no look has kept for work left on it, and the
/// pool's runner now, are refused, and nothing is removed.
#[test]
fn only_a_runner_kept_for_work_left_on_it_is_let_go() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);

    let draining = let_go(
        &machine,
        "first",
        &shown_of_a_stash(),
        &|_| Ok(0),
        &holds_a_stash,
    )
    .unwrap_err();
    let now = let_go(
        &machine,
        "first-fedcba98",
        &shown_of_a_stash(),
        &|_| Ok(0),
        &holds_a_stash,
    )
    .unwrap_err();
    let none = let_go(
        &machine,
        "nobody",
        &shown_of_a_stash(),
        &|_| Ok(0),
        &holds_a_stash,
    )
    .unwrap_err();

    assert!(
        draining.contains("not kept for work left on it"),
        "{draining}"
    );
    assert!(now.contains("not draining"), "{now}");
    assert!(none.contains("not draining"), "{none}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(only_looked(config.path()), "nothing is removed");
}

/// **A kept runner a chat runs on, or that does not answer, is not let go**: what runs there
/// would go with it.
#[test]
fn a_kept_runner_with_a_chat_on_it_or_that_does_not_answer_is_not_let_go() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    follow_and_drain(&machine, None, &|_| Ok(0), &holds_a_stash, &lists_nothing);

    let running = let_go(
        &machine,
        "first",
        &shown_of_a_stash(),
        &|_| Ok(1),
        &holds_a_stash,
    )
    .unwrap_err();
    let silent = let_go(
        &machine,
        "first",
        &shown_of_a_stash(),
        &|_| Err("down".into()),
        &holds_a_stash,
    )
    .unwrap_err();

    assert!(running.contains("1 chat"), "{running}");
    assert!(silent.contains("down"), "{silent}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(only_looked(config.path()), "nothing is removed");
}

/// **Only the work the person was shown goes** (ruled 2026-11-07): a runner that holds more now
/// than the ask named, or that does not say what it holds, stays, and what it holds now is what
/// Devices shows next.
#[test]
fn a_kept_runner_that_holds_more_than_the_person_was_shown_is_not_let_go() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    follow_and_drain(&machine, None, &|_| Ok(0), &holds_a_stash, &lists_nothing);
    let more = |to: &ToARunner| -> Result<Vec<String>, String> {
        let mut left = holds_a_stash(to)?;
        left.push("in project ide, HEAD of the project's own repository is at a commit no ref here reaches".to_owned());
        Ok(left)
    };

    let grown = let_go(&machine, "first", &shown_of_a_stash(), &|_| Ok(0), &more).unwrap_err();
    let silent = let_go(&machine, "first", &shown_of_a_stash(), &|_| Ok(0), &|_| {
        Err("down".into())
    })
    .unwrap_err();

    assert!(grown.contains("not shown"), "{grown}");
    assert!(silent.contains("down"), "{silent}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert_eq!(left_by(&machine.config, "first", "first").len(), 2);
    assert!(only_looked(config.path()), "nothing is removed");
}

/// **A kept runner whose last chat's work is still to come back is not let go**: a fetch would
/// bring it, and the ask did not name it.
#[test]
fn a_kept_runner_whose_work_is_still_to_be_fetched_is_not_let_go() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    follow_and_drain(&machine, None, &|_| Ok(0), &holds_a_stash, &lists_nothing);
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(plane, 1);
        store.keep_chat_on_pool(
            plane,
            7,
            purlis_core::machine::ChatOnPool {
                pool: "first".to_owned(),
                workspace: "ide".to_owned(),
                runner: Some("first".to_owned()),
                rest: Default::default(),
            },
        );
        store.leave_chat_on_pool(plane, 7);
    })
    .unwrap();

    let owed = let_go(
        &machine,
        "first",
        &shown_of_a_stash(),
        &|_| Ok(0),
        &holds_a_stash,
    )
    .unwrap_err();

    assert!(owed.contains("/planes/a"), "{owed}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(only_looked(config.path()), "nothing is removed");
}

/// The runner `first` as it is kept.
fn first(machine: &Machine) -> purlis_core::runners::Kept {
    runners::named(&machine.config, "first").unwrap().unwrap()
}

/// A machine in `config` whose pool `first` has the older runner `first`, which runs.
fn a_machine_with_a_running_older_runner(config: &std::path::Path) -> Machine {
    let machine = a_machine_whose_runners_were_started_again(config);
    a_pool_draining(&machine);
    drained_having_stopped_at(&machine, STOPPED_AT_SECS);
    machine
}

/// A runner that takes this desktop out of its peers.
fn unpairs(_: &ToARunner) -> Result<(), String> {
    Ok(())
}

/// Asked once, of a runner that runs, with nothing named as lost.
const ASKED: Asked<'static> = Asked {
    shown: &[],
    unchecked: false,
    discarding: false,
};

/// Whether `docker` was asked to remove the container and the home of `first`.
fn first_was_removed(config: &std::path::Path) -> (bool, bool) {
    let log = std::fs::read_to_string(config.join("log")).unwrap_or_default();
    (
        log.contains(&format!(
            "container rm --force --volumes {}",
            "a".repeat(64)
        )),
        log.lines().any(|line| {
            line.starts_with("volume rm ") && line.contains("purlis-runner-first-home")
        }),
    )
}

/// **Each older runner is listed with how it stands** (#10184): running, with the chats the last
/// look found, stopped, held, unchecked with what is left of it, or not read.
#[test]
fn an_older_runner_is_listed_with_how_it_stands() {
    let config = tempfile::tempdir().unwrap();
    let running = a_machine_with_a_running_older_runner(config.path());
    assert_eq!(
        older_standing(&running, &first(&running)),
        OlderStanding::Draining { chats: None }
    );
    follow_and_drain(&running, None, &|_| Ok(2), &nothing_held, &lists_nothing);
    assert_eq!(
        older_standing(&running, &first(&running)),
        OlderStanding::Draining { chats: Some(2) }
    );

    let config = tempfile::tempdir().unwrap();
    let stopped = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&stopped);
    drained_having_stopped_at(&stopped, STOPPED_AT_SECS);
    assert_eq!(
        older_standing(&stopped, &first(&stopped)),
        OlderStanding::Stopped
    );
    let locked = runners::lock(config.path());
    runners::note_locked(config.path(), "first", |kept| kept.held = true, &locked).unwrap();
    drop(locked);
    assert_eq!(
        older_standing(&stopped, &first(&stopped)),
        OlderStanding::Held
    );

    let config = tempfile::tempdir().unwrap();
    let silent = a_machine_whose_runners_are_suspended(config.path());
    a_stopped_runner_that_did_not_answer(&silent);
    assert_eq!(
        older_standing(&silent, &first(&silent)),
        OlderStanding::NotChecked {
            left: NotChecked::Stopped
        }
    );

    // This one's docker answers nothing of a container.
    let config = tempfile::tempdir().unwrap();
    let not_read = a_machine(config.path());
    a_pool_draining(&not_read);
    assert_eq!(
        older_standing(&not_read, &first(&not_read)),
        OlderStanding::NotRead
    );
}

/// **A running older runner with nothing special about it is removed by hand** (#10184): its
/// container and its home volume are gone, and the pool and its runner now stay.
#[test]
fn an_older_runner_removed_by_hand_goes_with_its_home_and_the_pool_stays() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_a_running_older_runner(config.path());

    let came = remove_older(
        &machine,
        "first",
        &ASKED,
        &|_| Ok(0),
        &nothing_held,
        &unpairs,
    )
    .unwrap();

    assert_eq!(came, OlderRemoval::Removed { left: None });
    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert_eq!(first_was_removed(config.path()), (true, true));
    assert_eq!(runners::pools(&machine.config).unwrap().len(), 1);
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(
        !log.contains(&format!(
            "container rm --force --volumes {}",
            "b".repeat(64)
        )),
        "the pool's runner now is untouched: {log}"
    );
}

/// **Its image goes with it, at the press and not at the next look** (#10755), and the image of
/// the pool's runner now stays.
#[test]
fn an_older_runner_removed_by_hand_takes_its_image_with_it() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_a_running_older_runner(config.path());
    its_docker_holds(config.path(), &[OLD, NEW]);
    made_on_engine_a(&machine);

    remove_older(
        &machine,
        "first",
        &ASKED,
        &|_| Ok(0),
        &nothing_held,
        &unpairs,
    )
    .unwrap();

    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert!(!image_file(config.path(), OLD).exists());
    assert!(image_file(config.path(), NEW).exists());
}

/// **It stays while anything on it was not named** (#10184): a chat that runs there, one that does
/// not say, work the ask did not show, or work a fetch would still bring. The pool's runner now,
/// and one not kept, are never removed this way.
#[test]
fn an_older_runner_stays_where_something_on_it_was_not_named() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_a_running_older_runner(config.path());
    let refused = |runner: &str,
                   chats: &dyn Fn(&ToARunner) -> Result<u32, String>,
                   left: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>| {
        remove_older(&machine, runner, &ASKED, chats, left, &unpairs).unwrap_err()
    };

    let chat = refused("first", &|_| Ok(1), &nothing_held);
    let silent = refused("first", &|_| Err("down".into()), &nothing_held);
    let work = refused("first", &|_| Ok(0), &holds_a_stash);
    let now = refused("first-fedcba98", &|_| Ok(0), &nothing_held);
    let none = refused("nobody", &|_| Ok(0), &nothing_held);
    let plane = std::path::Path::new("/planes/a");
    work_owed_into(&machine, plane);
    let owed = refused("first", &|_| Ok(0), &nothing_held);

    assert!(chat.contains("1 chat"), "{chat}");
    assert!(silent.contains("down"), "{silent}");
    assert!(work.contains("not shown"), "{work}");
    assert!(now.contains("not an older runner"), "{now}");
    assert!(none.contains("not an older runner"), "{none}");
    assert!(owed.contains("/planes/a"), "{owed}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert_eq!(first_was_removed(config.path()), (false, false));
}

/// **Work the ask named goes with it** (#10184), as Let it go in Devices lets it.
#[test]
fn an_older_runner_goes_with_the_work_the_ask_named() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_a_running_older_runner(config.path());

    remove_older(
        &machine,
        "first",
        &Asked {
            shown: &shown_of_a_stash(),
            ..ASKED
        },
        &|_| Ok(0),
        &holds_a_stash,
        &unpairs,
    )
    .unwrap();

    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert_eq!(
        left_by(&machine.config, "first", "first"),
        Vec::<String>::new()
    );
}

/// **Conversations are asked of twice** (ruled 2026-11-02): the first answer removes nothing and
/// holds the runner for them, and discarding them removes it with its home.
#[test]
fn an_older_runner_that_holds_conversations_goes_only_once_they_are_discarded() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_a_running_older_runner(config.path());
    std::fs::write(config.path().join("conversations"), "conversations 1 1 0\n").unwrap();

    let came = remove_older(
        &machine,
        "first",
        &ASKED,
        &|_| Ok(0),
        &nothing_held,
        &unpairs,
    )
    .unwrap();
    assert_eq!(came, OlderRemoval::HoldsConversations { unread: None });
    assert!(first(&machine).held);
    let again = remove_older(
        &machine,
        "first",
        &ASKED,
        &|_| Ok(0),
        &nothing_held,
        &unpairs,
    )
    .unwrap();
    assert_eq!(again, OlderRemoval::HoldsConversations { unread: None });
    assert_eq!(first_was_removed(config.path()), (false, false));

    let came = remove_older(
        &machine,
        "first",
        &Asked {
            discarding: true,
            ..ASKED
        },
        &|_| panic!("a held runner is not asked"),
        &|_| panic!("it is not asked what it holds"),
        &unpairs,
    )
    .unwrap();

    assert_eq!(came, OlderRemoval::Removed { left: None });
    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert_eq!(first_was_removed(config.path()), (true, true));
}

/// **A home that could not be read is said so, and goes only on a second answer** (#10184): it may
/// hold conversations nobody was told of.
#[test]
fn an_older_runner_whose_home_could_not_be_read_goes_only_once_asked_again() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_a_running_older_runner(config.path());
    std::fs::write(config.path().join("conversations"), "").unwrap();

    let came = remove_older(
        &machine,
        "first",
        &ASKED,
        &|_| Ok(0),
        &nothing_held,
        &unpairs,
    )
    .unwrap();
    assert!(
        matches!(&came, OlderRemoval::HoldsConversations { unread: Some(why) } if !why.is_empty()),
        "{came:?}"
    );
    assert!(!first(&machine).held);
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);

    remove_older(
        &machine,
        "first",
        &Asked {
            discarding: true,
            ..ASKED
        },
        &|_| Ok(0),
        &nothing_held,
        &unpairs,
    )
    .unwrap();
    assert_eq!(names(&machine), ["first-fedcba98"]);
}

/// **A stopped one is removed only where the ask said it goes unchecked** (#10184): it is not
/// woken, and one that stopped since it was shown running is refused.
#[test]
fn a_stopped_older_runner_is_removed_only_where_the_ask_said_it_is_unchecked() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_whose_runners_are_suspended(config.path());
    a_pool_draining(&machine);
    drained_having_stopped_at(&machine, STOPPED_AT_SECS);
    let chats = |_: &ToARunner| panic!("a stopped runner runs no chat");
    let left = |_: &ToARunner| panic!("a stopped runner is not asked what it holds");

    let refused = remove_older(&machine, "first", &ASKED, &chats, &left, &unpairs).unwrap_err();
    assert!(refused.contains("does not run now"), "{refused}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);

    remove_older(
        &machine,
        "first",
        &Asked {
            unchecked: true,
            ..ASKED
        },
        &chats,
        &left,
        &unpairs,
    )
    .unwrap();

    assert_eq!(names(&machine), ["first-fedcba98"]);
    assert_eq!(first_was_removed(config.path()), (true, true));
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("start "), "{log}");
}

/// **One whose state Docker does not say is never taken for stopped** (#10184): a chat may run
/// there, so it stays whatever was answered.
#[test]
fn an_older_runner_docker_says_nothing_of_is_not_removed() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    assert_eq!(
        older_standing(&machine, &first(&machine)),
        OlderStanding::NotRead
    );

    for discarding in [false, true] {
        let refused = remove_older(
            &machine,
            "first",
            &Asked {
                unchecked: true,
                discarding,
                ..ASKED
            },
            &|_| Ok(0),
            &nothing_held,
            &unpairs,
        )
        .unwrap_err();
        assert!(refused.contains("did not say"), "{refused}");
    }
    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert_eq!(first_was_removed(config.path()), (false, false));
}

/// **One that holds work and conversations is not held for them** (#10184): put away, the second
/// ask leaves the work listed, and Bring back is not offered, which would remove it unnamed.
#[test]
fn an_older_runner_with_work_and_conversations_keeps_both_when_the_second_ask_is_put_away() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_with_a_running_older_runner(config.path());
    std::fs::write(config.path().join("conversations"), "conversations 1 1 0\n").unwrap();
    let shown = shown_of_a_stash();
    let asked = |discarding| {
        remove_older(
            &machine,
            "first",
            &Asked {
                shown: &shown,
                unchecked: false,
                discarding,
            },
            &|_| Ok(0),
            &holds_a_stash,
            &unpairs,
        )
        .unwrap()
    };

    assert_eq!(
        asked(false),
        OlderRemoval::HoldsConversations { unread: None }
    );
    assert!(!first(&machine).held);
    assert_eq!(left_by(&machine.config, "first", "first").len(), 1);
    assert_eq!(first_was_removed(config.path()), (false, false));

    assert_eq!(asked(true), OlderRemoval::Removed { left: None });
    assert_eq!(names(&machine), ["first-fedcba98"]);
}

/// **A build anyone is given offers only its own release's image** (#7780): the scenario run's
/// image variable is never read outside the `e2e` build, whatever the environment holds.
#[test]
#[cfg(not(feature = "e2e"))]
fn a_build_anyone_is_given_never_offers_the_scenario_runs_image() {
    assert_eq!(scenario_image(|_| Some(NEW.to_owned())), None);
}

/// **The scenario build offers a new pool the image its run names** (#7780), so the one press of
/// Trust and create the pool can be walked end to end; where the run names none, or no image by
/// digest, it offers what any build would.
#[test]
#[cfg(feature = "e2e")]
fn the_scenario_build_offers_the_image_its_run_names() {
    let named = |value: &'static str| {
        move |name: &str| (name == SCENARIO_IMAGE_VARIABLE).then(|| value.to_owned())
    };
    assert_eq!(
        scenario_image(named(NEW)),
        Some(RunnerImageOffered::Ours {
            image: NEW.to_owned()
        })
    );
    assert_eq!(scenario_image(named("  ")), None);
    assert_eq!(
        scenario_image(named("localhost:5000/purlis-runner:candidate")),
        None
    );
    assert_eq!(scenario_image(|_| None), None);
}

const DEV_OLD: &str = "ghcr.io/purlis/purlis-runner@sha256:1111111111111111111111111111111111111111111111111111111111111111";
const DEV_NEW: &str = "ghcr.io/purlis/purlis-runner@sha256:2222222222222222222222222222222222222222222222222222222222222222";

fn pool_of(name: &str, image: &str, kind: purlis_core::runnerimage::Kind) -> Pool {
    Pool::new(name, Image::pinned(image).unwrap(), Set::default())
        .unwrap()
        .of_kind(kind)
}

/// **A pool follows the same kind of image it is on** (#9610): one that runs chats moves to the
/// release's runner image, one that builds code to its dev-lane image, and a team's own moves
/// to neither.
#[test]
fn a_pool_follows_the_same_kind_of_image_at_each_update() {
    use purlis_core::runnerimage::Kind;
    let named = Named {
        runner: Image::pinned(NEW).unwrap(),
        dev_lane: Some(Image::pinned(DEV_NEW).unwrap()),
    };
    assert_eq!(
        follows(&pool_of("chats", OLD, Kind::Runner), &named),
        Follows::To(&named.runner)
    );
    assert_eq!(
        follows(&pool_of("builds", DEV_OLD, Kind::DevLane), &named),
        Follows::To(named.dev_lane.as_ref().unwrap())
    );
    assert_eq!(
        follows(&pool_of("chats", NEW, Kind::Runner), &named),
        Follows::Stays
    );
    assert_eq!(
        follows(&pool_of("builds", DEV_NEW, Kind::DevLane), &named),
        Follows::Stays
    );
    let team = "registry.example/team/runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    assert_eq!(
        follows(&pool_of("team", team, Kind::Runner), &named),
        Follows::Stays
    );
}

/// **A pool that builds code never drops to the image with no tools** (#9610): where the release
/// names no dev-lane image, it stays on the one it has, nothing is made, and a line says why.
#[test]
fn a_pool_that_builds_code_stays_where_the_release_names_no_dev_lane_image() {
    use purlis_core::runnerimage::Kind;
    let named = Named {
        runner: Image::pinned(NEW).unwrap(),
        dev_lane: None,
    };
    let builds = pool_of("builds", DEV_OLD, Kind::DevLane);
    assert_eq!(follows(&builds, &named), Follows::NoDevLane);

    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    runners::record_pool(&machine.config, &builds).unwrap();

    let said = follow_pools(&machine, &named);

    assert_eq!(runners::pools(&machine.config).unwrap(), vec![builds]);
    assert!(
        only_looked(config.path()),
        "docker was asked to make something"
    );
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("builds code"), "{said:?}");
}

/// **A pool said to build code that runs the image with no tools is moved to its own kind's,
/// though its runner keeps this build's contract** (#10241): an update that ran over its kind
/// change left it there, and the contract, which both images keep, held it there. One on an older
/// image of its own kind is kept, as before (#10066), and one whose runner the person is changing
/// is left to that.
#[test]
fn a_pool_left_on_the_other_kinds_image_is_moved_whatever_its_contract() {
    use crate::dockerpools::PoolImageKind;
    use purlis_core::runnerimage::Kind;
    let named = Named {
        runner: Image::pinned(NEW).unwrap(),
        dev_lane: Some(Image::pinned(DEV_NEW).unwrap()),
    };
    let look = |image: &str, changing: bool| {
        let config = tempfile::tempdir().unwrap();
        let machine = a_machine(config.path());
        let docker = config.path().join("docker");
        let script = std::fs::read_to_string(&docker).unwrap();
        let says = format!(
            "'image inspect') echo '[{{\"Config\":{{\"User\":\"10001:10001\",\
             \"Env\":[\"HOME=/home/purlis\"],\"Labels\":{{\"{}\":\"{}\"}}}}}}]' ;; \
             'container ls')",
            purlis_core::runnerimage::CONTRACT_LABEL,
            purlis_core::runnerimage::contract(),
        );
        std::fs::write(&docker, script.replacen("'container ls')", &says, 1)).unwrap();
        machine.desktop_made().unwrap();
        runners::record_pool(&machine.config, &pool_of("builds", image, Kind::DevLane)).unwrap();
        let _changing = changing.then(|| {
            let told = crate::poolchange::Told::Row;
            let kind = PoolImageKind::DevLane;
            crate::poolchange::Changing::begin(config.path(), "builds", kind, told).unwrap()
        });
        follow_pools(&machine, &named)
    };

    assert!(look(DEV_OLD, false).is_empty(), "its contract keeps it");
    // This docker makes no runner, so the move it tries is said to have failed.
    let said = look(NEW, false);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("pool builds stays"), "{said:?}");
    assert!(look(NEW, true).is_empty(), "the person's change runs");
}

/// **What a look found of the dev-lane image is noted apart from the runner image** (#9610): the
/// row of a pool that builds code says whether its own kind was named.
#[test]
fn a_release_with_no_dev_lane_image_is_noted_for_the_pools_that_build_code() {
    use purlis_core::runnerimage::Kind;
    note_named_as(Kind::DevLane, &Ok(Found::NoneNamed));
    assert_eq!(this_versions_image_named_as(Kind::DevLane), Some(false));
    assert_eq!(this_versions_image_noted_as(Kind::DevLane), None);

    note_named_as(
        Kind::DevLane,
        &Ok(Found::Named(Image::pinned(DEV_NEW).unwrap())),
    );
    assert_eq!(this_versions_image_named_as(Kind::DevLane), Some(true));
    assert_eq!(
        this_versions_image_noted_as(Kind::DevLane),
        Some(Image::pinned(DEV_NEW).unwrap())
    );
}

/// **One look at a draining runner at a time** (#10410): a change of a pool's image looks at once,
/// and the timer's look may be at the same runner. The second waits its turn, then finds the
/// runner gone and asks it nothing: both draining it, one would remove the home the other reads.
#[test]
fn a_second_look_at_a_draining_runner_waits_for_the_first() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    let second_asked = AtomicBool::new(false);
    let (reached, first_there) = std::sync::mpsc::channel::<()>();
    let (go_on, told) = std::sync::mpsc::channel::<()>();
    let (first, second) = (machine.clone(), machine.clone());

    std::thread::scope(|scope| {
        scope.spawn(move || {
            let chats_on = |_: &ToARunner| {
                reached.send(()).unwrap();
                told.recv().unwrap();
                Ok(0)
            };
            drain_pool(&first, "first", &chats_on, &nothing_held, &lists_nothing);
        });
        first_there.recv().unwrap();
        let looking = scope.spawn(|| {
            let chats_on = |_: &ToARunner| {
                second_asked.store(true, Ordering::SeqCst);
                Ok(0)
            };
            drain_pool(&second, "first", &chats_on, &nothing_held, &lists_nothing)
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        // Asserted once the first may go on: a failure before it would leave the scope waiting.
        let waited = !looking.is_finished();
        go_on.send(()).unwrap();
        let said = looking.join().unwrap();
        assert!(waited, "it waits while the first looks");
        assert!(said.is_empty(), "nothing is left to say");
    });

    assert!(!second_asked.load(Ordering::SeqCst));
    assert_eq!(names(&machine), ["first-fedcba98"]);
}

/// Whether runner `first` is held.
fn first_is_held(config: &std::path::Path) -> bool {
    purlis_core::runners::named(config, "first")
        .unwrap()
        .unwrap()
        .held
}

/// Runner `first` is noted as made on `engine-a` with a home of its own, as one made since the mark
/// is: nothing is carried from another by a look.
fn first_was_made_since_the_mark(machine: &Machine) {
    let locked = purlis_core::runners::lock(&machine.config);
    purlis_core::runners::note_locked(
        &machine.config,
        "first",
        |kept| {
            kept.engine = Some("engine-a".to_owned());
            kept.home_created = Some("2026-11-08T00:00:00Z".to_owned());
        },
        &locked,
    )
    .unwrap();
}

/// **An earlier older runner waits for a newer one's conversations to go first** (#10753): a chat
/// that moved on with its pool has its later turns there, and an old copy would take their place.
#[test]
fn the_newest_older_runners_conversations_are_carried_first() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    first_was_made_since_the_mark(&machine);
    let ours = machine.desktop_made().unwrap().pinned();
    runners::succeed_locked(
        config.path(),
        "first",
        &made("first-third", NEW, 'c'),
        &answers("01JB0RUNNER0000000000000002"),
        &ours,
        &runners::lock(config.path()),
    )
    .unwrap();
    std::fs::write(config.path().join("conversations"), "conversations 3 0 0\n").unwrap();

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert!(names(&machine).contains(&"first".to_owned()), "{said:?}");
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("purlis-runner-first-carry"), "{log}");
}

/// **An older runner whose conversations are all carried goes without a press** (#10753): they are
/// copied to the pool's runner once no chat is left on it, and then it is drained.
#[test]
fn an_older_runner_whose_conversations_are_carried_goes_without_a_press() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    first_was_made_since_the_mark(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 3 0 0\n").unwrap();

    let running = follow_and_drain(&machine, None, &|_| Ok(1), &nothing_held, &lists_nothing);
    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{running:?}");
    assert!(
        only_looked(config.path()),
        "nothing is copied from under a chat"
    );

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    let copied = log.find("--name purlis-runner-first-carry");
    let removed = log.find("container rm ");
    assert!(copied.is_some() && copied < removed, "{log}");
}

/// **A copy cut short leaves the older runner whole, and the next look finishes it** (#10753): the
/// look whose copy did not finish does not drain it either, so its container and its home stay. The
/// next one copies them, and only then removes both.
#[test]
fn a_look_whose_copy_is_cut_short_removes_nothing_and_the_next_one_finishes() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    first_was_made_since_the_mark(&machine);
    std::fs::write(config.path().join("conversations"), "conversations 3 0 0\n").unwrap();
    let cut_short = config.path().join("cut-short");
    std::fs::write(&cut_short, "").unwrap();
    let log = || std::fs::read_to_string(config.path().join("log")).unwrap();
    // Where in the log its container, and its home, are first removed.
    let container_goes = |log: &str| {
        log.find(&format!(
            "container rm --force --volumes {}",
            "a".repeat(64)
        ))
    };
    let home_goes = |log: &str| {
        log.match_indices("volume rm ")
            .map(|(at, _)| at)
            .find(|at| {
                let line = log[*at..].lines().next().unwrap_or_default();
                line.contains("purlis-runner-first-home")
            })
    };

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    let first_look = log();
    assert!(first_look.contains("-first-read "), "{first_look}");
    assert!(first_look.contains("-first-carry "), "{first_look}");
    assert_eq!(names(&machine), ["first", "first-fedcba98"], "{said:?}");
    assert!(!first_is_held(config.path()));
    assert_eq!(container_goes(&first_look), None, "{first_look}");
    assert_eq!(home_goes(&first_look), None, "{first_look}");

    std::fs::remove_file(&cut_short).unwrap();
    std::fs::write(config.path().join("log"), "").unwrap();
    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    let next_look = log();
    let copied = next_look.find("-first-carry ").expect(&next_look);
    assert!(
        copied < container_goes(&next_look).expect(&next_look),
        "{next_look}"
    );
    assert!(
        copied < home_goes(&next_look).expect(&next_look),
        "{next_look}"
    );
}

/// **One held by an earlier purlis, or before its profile was kept, goes too** (#10753): a look
/// carries what it holds, and it is looked at as any other.
#[test]
fn a_held_runner_whose_conversations_are_carried_later_goes_without_a_press() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    first_was_made_since_the_mark(&machine);
    purlis_core::pools::hold(config.path(), "first").unwrap();
    std::fs::write(config.path().join("conversations"), "conversations 3 0 0\n").unwrap();

    let said = follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first-fedcba98"], "{said:?}");
    assert!(said[0].contains("held no more"), "{said:?}");
}

/// **A held runner with a chat open on it stays, and nothing is copied from it** (#10753).
#[test]
fn a_held_runner_with_a_chat_on_it_is_not_carried() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    first_was_made_since_the_mark(&machine);
    purlis_core::pools::hold(config.path(), "first").unwrap();
    std::fs::write(config.path().join("conversations"), "conversations 3 0 0\n").unwrap();

    follow_and_drain(&machine, None, &|_| Ok(1), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(first_is_held(config.path()));
    let log = std::fs::read_to_string(config.path().join("log")).unwrap();
    assert!(!log.contains("purlis-runner-first-carry"), "{log}");
}

/// **What could not be carried is kept to be named** (#10753), for as long as the runner is held.
#[test]
fn a_conversation_that_could_not_be_carried_holds_the_runner_and_is_named() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine(config.path());
    a_pool_draining(&machine);
    first_was_made_since_the_mark(&machine);
    std::fs::write(
        config.path().join("conversations"),
        "left opencode - ses_abc\nconversations 3 1 1\n",
    )
    .unwrap();
    assert_eq!(not_carried_by(config.path(), "first", "first"), None);

    follow_and_drain(&machine, None, &|_| Ok(0), &nothing_held, &lists_nothing);

    assert_eq!(names(&machine), ["first", "first-fedcba98"]);
    assert!(first_is_held(config.path()));
    let left = not_carried_by(config.path(), "first", "first").unwrap();
    assert_eq!(left.rule, None);
    assert_eq!(left.left.len(), 1);
    assert_eq!(left.left[0].id.as_deref(), Some("ses_abc"));
    assert_eq!(
        left.left[0].why,
        purlis_core::dockerpool::NotCopied::Opencode
    );

    forget_waiting_on(config.path(), "first", "first");
    assert_eq!(not_carried_by(config.path(), "first", "first"), None);
}

/// One look at the draining runners of the machine in `config`, `chats` of them on each, and the
/// clearing it started: with the runners kept as the links to those gone were ended, or none where
/// they were not. A look a clearing holds up fails here, rather than waiting for it.
fn a_look(
    config: &std::path::Path,
    chats: u32,
) -> (
    Option<Vec<String>>,
    Option<tauri::async_runtime::JoinHandle<()>>,
) {
    let machine = a_machine(config);
    let looked = a_machine(config);
    // On a blocking thread, as a look's own work is.
    let drains = tauri::async_runtime::spawn_blocking(move || {
        follow_and_drain(&looked, None, &|_| Ok(chats), &nothing_held, &lists_nothing)
    });
    let mut kept = None;
    let clears = a_machine(config);
    let (drained, clearing) = tauri::async_runtime::block_on(async {
        tokio::time::timeout(
            std::time::Duration::from_secs(20),
            homes_cleared_after(
                drains,
                || kept = Some(names(&machine)),
                config,
                Stopped::Draining,
                move |_| Ok(clears),
            ),
        )
        .await
    })
    .expect("a look does not wait for the clearing");
    drained.expect("the drains were looked at");
    (kept, clearing)
}

/// **A clearing that is still going holds up neither the end of the links to a runner gone nor the
/// next look at the draining ones** (#10754): it may take ten minutes for each home.
#[test]
fn a_clearing_still_going_holds_up_neither_the_links_end_nor_the_next_drain_look() {
    let config = tempfile::tempdir().unwrap();
    a_pool_draining(&a_machine(config.path()));
    let held = crate::off_the_main_thread::gate::close(CLEARING_HOMES);

    let (kept, clearing) = a_look(config.path(), 1);
    assert_eq!(kept.unwrap(), ["first", "first-fedcba98"]);
    let clearing = clearing.expect("the look started a clearing");

    // Its last chat ended: the next look removes it, and the links to it end.
    let (kept, _) = a_look(config.path(), 0);
    assert_eq!(
        kept.expect("the links to the runner gone were ended"),
        ["first-fedcba98"]
    );

    drop(held);
    tauri::async_runtime::block_on(clearing).unwrap();
}

/// **At most one clearing goes at a time** (#10754): a look that finds one going starts none, and
/// the first look after it ended starts the next.
#[test]
fn a_look_that_finds_a_clearing_going_starts_none() {
    let config = tempfile::tempdir().unwrap();
    a_pool_draining(&a_machine(config.path()));
    let held = crate::off_the_main_thread::gate::close(CLEARING_HOMES);
    let (_, first) = a_look(config.path(), 1);
    let first = first.expect("the look started a clearing");

    let (_, second) = a_look(config.path(), 1);
    assert!(second.is_none(), "a second clearing was started beside it");

    drop(held);
    tauri::async_runtime::block_on(first).unwrap();
    let (_, third) = a_look(config.path(), 1);
    tauri::async_runtime::block_on(third.expect("the next look starts one")).unwrap();
}
