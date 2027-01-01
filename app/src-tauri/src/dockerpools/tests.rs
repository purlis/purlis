// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use purlis_core::poolsetup::asked::millicpus_of;

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn adding(name: &str) -> PoolAdding {
    PoolAdding {
        name: name.into(),
        image: IMAGE.into(),
        cpus: None,
        memory_mib: None,
        processes: None,
        tmp_mib: None,
        suspend_after: None,
        frames: None,
        width: None,
        on: None,
        trust: None,
        image_kind: None,
    }
}

#[test]
fn cpus_are_typed_as_a_number_to_the_thousandth() {
    for (typed, millicpus) in [
        ("2", 2000),
        ("0.5", 500),
        ("1.25", 1250),
        (" 3 ", 3000),
        ("0.001", 1),
    ] {
        assert_eq!(millicpus_of(typed), Ok(millicpus), "{typed}");
    }
    for refused in ["", "two", "1.0005", "-1", "1,5", ".5", "1.", "99999999"] {
        assert!(millicpus_of(refused).is_err(), "{refused:?} was taken");
    }
}

#[test]
fn a_pool_takes_the_limits_typed_and_the_defaults_for_the_rest() {
    let pool = pool_of(&PoolAdding {
        cpus: Some("1.5".into()),
        memory_mib: Some(2048),
        ..adding("builds")
    })
    .unwrap();
    assert_eq!(
        row(&pool, &std::collections::BTreeSet::new()).limits,
        PoolLimitsShown {
            cpus: "1.5".into(),
            memory_mib: 2048,
            processes: 1024,
            tmp_mib: 1024,
        }
    );
    // An empty CPUs field is the default.
    let pool = pool_of(&PoolAdding {
        cpus: Some(" ".into()),
        ..adding("builds")
    })
    .unwrap();
    assert_eq!(
        row(&pool, &std::collections::BTreeSet::new()).limits.cpus,
        "2"
    );
}

#[test]
fn a_pool_takes_its_browser_frame_limits_as_typed() {
    let pool = pool_of(&PoolAdding {
        frames: Some(30),
        width: Some(1920),
        ..adding("builds")
    })
    .unwrap();
    assert_eq!(
        pool.link_frames(),
        purlis_session_protocol::browsing::LinkFrames {
            frames: 30,
            width: 1920
        }
    );
}

#[test]
fn a_pool_the_core_would_refuse_is_refused_in_its_words() {
    for (adding, says) in [
        (
            PoolAdding {
                image: "ghcr.io/purlis/purlis-runner:latest".into(),
                ..adding("builds")
            },
            "digest",
        ),
        (adding("Builds"), "cannot name a pool"),
        (
            PoolAdding {
                memory_mib: Some(100),
                ..adding("builds")
            },
            "memory",
        ),
        // #3297: a pool's browser frame limits, each within its bounds.
        (
            PoolAdding {
                frames: Some(61),
                ..adding("builds")
            },
            "frames",
        ),
        (
            PoolAdding {
                width: Some(70_000),
                ..adding("builds")
            },
            "widest browser frame",
        ),
    ] {
        let refused = pool_of(&adding).unwrap_err();
        assert!(refused.contains(says), "{refused}");
    }
}

#[test]
fn the_pools_are_listed_with_a_new_pools_defaults() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(pools_on(config.path()).unwrap().pools, Vec::new());
    purlis_core::runners::record_pool(config.path(), &pool_of(&adding("builds")).unwrap()).unwrap();
    let shown = pools_on(config.path()).unwrap();
    assert_eq!(shown.pools.len(), 1);
    assert_eq!(shown.pools[0].name, "builds");
    assert_eq!(shown.pools[0].image, IMAGE);
    assert_eq!(shown.defaults.cpus, "2");
    assert_eq!(shown.defaults.memory_mib, 4096);
    assert_eq!(shown.suspend_after, "24h");
    assert_eq!(shown.pools[0].suspend_after, "24h");
}

/// #9925: a pool no chat has started on is offered Finish setup on its row, and one a chat has
/// started on is not.
#[test]
fn a_pool_no_chat_has_started_on_is_listed_as_unfinished() {
    let config = tempfile::tempdir().unwrap();
    // A machine that counts chats already: the pools below are kept since.
    purlis_core::poolsetup::unfinished(config.path()).unwrap();
    for name in ["builds", "tests"] {
        purlis_core::runners::record_pool(config.path(), &pool_of(&adding(name)).unwrap()).unwrap();
    }
    purlis_core::poolsetup::chat_started_on(config.path(), "tests", 1).unwrap();

    let shown = pools_on(config.path()).unwrap();

    let unfinished: Vec<(&str, Option<bool>)> = shown
        .pools
        .iter()
        .map(|pool| (pool.name.as_str(), pool.unfinished))
        .collect();
    assert_eq!(unfinished, [("builds", Some(true)), ("tests", None)]);
}

#[test]
fn a_pool_takes_the_time_typed_before_its_runner_suspends_and_a_day_when_empty() {
    let typed = |after: Option<&str>| {
        pool_of(&PoolAdding {
            suspend_after: after.map(str::to_owned),
            ..adding("builds")
        })
        .map(|pool| row(&pool, &std::collections::BTreeSet::new()).suspend_after)
    };
    assert_eq!(typed(Some("12h")).as_deref(), Ok("12h"));
    assert_eq!(typed(Some(" 90m ")).as_deref(), Ok("90m"));
    assert_eq!(typed(Some("120m")).as_deref(), Ok("2h"));
    assert_eq!(typed(Some("")).as_deref(), Ok("24h"));
    assert_eq!(typed(None).as_deref(), Ok("24h"));
    for refused in ["a day", "1d", "10s", "1000h", "-1h"] {
        assert!(typed(Some(refused)).is_err(), "{refused:?} was taken");
    }
}

#[cfg(unix)]
#[test]
fn a_workspace_is_set_to_run_its_chats_only_on_a_pool_this_machine_keeps() {
    // A change of Runs on rechecks the marks other tests read (#4591).
    let _marks = crate::notheld::rechecking();
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(config.path(), |store| store.remember(plane, 1)).unwrap();
    assert_eq!(
        chats_run_on_at(config.path(), plane, "app").unwrap(),
        ChatsRunOn {
            pool: None,
            here: false,
            project: None,
            pools: Vec::new(),
        }
    );
    // A pool this machine does not keep is refused, and nothing is set.
    let refused = set_chats_run_on_at(config.path(), plane, "app", Some("builds")).unwrap_err();
    assert!(refused.contains("builds"), "{refused}");
    assert_eq!(
        chats_run_on_at(config.path(), plane, "app").unwrap().pool,
        None
    );
    // This machine is always one to choose.
    let chosen = set_chats_run_on_at(config.path(), plane, "app", None).unwrap();
    assert_eq!((chosen.pool, chosen.here), (None, true));
    // Following the project again is a setting of its own (#4536).
    let followed = follow_project_chats_run_on_at(config.path(), plane, "app").unwrap();
    assert_eq!((followed.pool, followed.here), (None, false));
}

#[test]
fn a_project_is_set_to_run_its_chats_only_on_a_pool_this_machine_keeps() {
    // A change of Runs on rechecks the marks other tests read (#4591).
    let _marks = crate::notheld::rechecking();
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(config.path(), |store| store.remember(plane, 1)).unwrap();
    let refused = set_project_chats_run_on_at(config.path(), plane, Some("builds")).unwrap_err();
    assert!(refused.contains("builds"), "{refused}");
    assert_eq!(
        project_chats_run_on_at(config.path(), plane).unwrap().pool,
        None
    );
}

#[test]
fn what_names_a_pool_is_listed_by_project_with_its_directory_name() {
    let config = tempfile::tempdir().unwrap();
    let shop = std::path::Path::new("/planes/shop");
    let docs = std::path::Path::new("/planes/docs");
    purlis_core::machine::update(config.path(), |store| {
        store.remember(shop, 1);
        store.remember(docs, 2);
        store
            .set_project_chats_run_on(shop, Some("builds"))
            .unwrap();
        store.set_chats_run_on(shop, "api", Some("builds")).unwrap();
        store.set_chats_run_on(docs, "site", Some("other")).unwrap();
    })
    .unwrap();
    assert_eq!(
        pool_named_by_on(config.path(), "builds").unwrap(),
        [PoolNamedBy {
            path: "/planes/shop".to_owned(),
            name: "shop".to_owned(),
            project: true,
            workspaces: vec!["api".to_owned()],
        }]
    );
    assert_eq!(pool_named_by_on(config.path(), "gone").unwrap(), []);
}

#[test]
fn a_runners_version_that_could_not_be_read_says_why_safely() {
    let (runner, why) = version_read(Err(
        "docker exec failed:\n\u{202E}tcp://someone:hidden@engine".to_owned(),
    ));
    assert_eq!(runner, None);
    assert_eq!(why.as_deref(), Some("docker exec failed: tcp://…@engine"));
    assert_eq!(
        version_read(Ok("0.9.0".to_owned())),
        (Some("0.9.0".to_owned()), None)
    );
}

#[test]
fn what_a_removal_left_and_why_a_pool_was_refused_are_said_safely() {
    assert_eq!(
        left_said(Some(
            "container: docker rm failed:\nbusy\u{200B}".to_owned()
        ))
        .as_deref(),
        Some("container: docker rm failed: busy")
    );
    assert_eq!(left_said(None), None);
    assert_eq!(
        refused_said("docker create failed: ssh://someone:hidden@host\u{202E} said no"),
        "docker create failed: ssh://…@host said no"
    );
}

/// How a runner was made to suspend is said as `runners.json` spells a pool's time (#3717).
#[cfg(unix)]
#[test]
fn how_a_runner_was_made_to_suspend_is_said_as_a_pools_time_is() {
    use purlis_core::dockerpool::MadeSuspending;
    assert_eq!(suspends_shown(MadeSuspending::Never), PoolSuspends::Never);
    assert_eq!(
        suspends_shown(MadeSuspending::After(std::time::Duration::from_secs(
            90 * 60
        ))),
        PoolSuspends::After {
            after: "90m".into()
        }
    );
    assert_eq!(
        serde_json::to_value(PoolSuspends::After {
            after: "24h".into()
        })
        .ok(),
        Some(serde_json::json!({"made": "after", "after": "24h"}))
    );
}

/// **A pool's links end once it is gone from this machine**: not while a removal left it kept, and
/// also where what this machine keeps cannot be read.
#[cfg(unix)]
#[test]
fn a_pools_links_end_once_it_is_gone_and_not_while_it_is_kept() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    let path = purlis_core::machine::dir(config.path()).join(purlis_core::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let write = |text: String| {
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    write(
        serde_json::json!({
            "version": 1,
            "pools": [{ "name": "builds", "kind": "docker", "image": image }],
            "runners": [],
        })
        .to_string(),
    );
    let window = std::sync::Arc::new(crate::hostedsessions::Connection::default());
    let _pool = window.to_a_pool("builds");
    links_end_once_gone(&window, config.path(), "builds", false);
    assert_eq!(window.removals_of("builds"), 0, "still kept");
    write(serde_json::json!({"version": 1, "pools": [], "runners": []}).to_string());
    links_end_once_gone(&window, config.path(), "builds", false);
    assert_eq!(window.removals_of("builds"), 1, "gone");
    write("not json".to_owned());
    links_end_once_gone(&window, config.path(), "builds", false);
    assert_eq!(window.removals_of("builds"), 2, "cannot be read");
    let _ = window
        .to_a_pool("builds")
        .ran_unsandboxed(&purlis_core::runnertaint::Marked::now(
            purlis_core::runnertaint::Cause::Ran,
            None,
        ));
    links_end_once_gone(&window, config.path(), "builds", false);
    assert!(
        window.untrusts("builds"),
        "only a pool seen to be gone lets go of what is held against its name"
    );
}

/// Forgetting a pool on another engine takes that engine's word for where its runner is, so it is
/// refused unless the engine is shown to be the person's own. A pool on its own engine isn't asked.
#[cfg(unix)]
#[test]
fn a_removal_from_another_engine_is_refused_unless_that_engine_is_your_own() {
    let not = || Err("Docker's context names another machine".to_owned());
    let yes = || Ok(std::path::PathBuf::from("/var/run/docker.sock"));
    let refused = elsewhere_only_from_your_own("builds", true, not).expect_err("refused");
    assert!(refused.contains("Pool builds was not removed"), "{refused}");
    assert!(refused.contains("another machine"), "{refused}");
    assert_eq!(elsewhere_only_from_your_own("builds", true, yes), Ok(()));
    assert_eq!(elsewhere_only_from_your_own("builds", false, not), Ok(()));
}

/// **Start chat's Runs on row says where a chat would run and which level says so** (#4536):
/// the workspace's own word, else the project's, else this machine; a chat at the project's root
/// runs here and is offered no pool.
#[test]
fn where_a_new_chat_would_run_is_said_with_the_level_that_decides_it() {
    let config = tempfile::tempdir().unwrap();
    let plane = std::path::Path::new("/planes/a");
    purlis_core::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store
            .set_project_chats_run_on(plane, Some("builds"))
            .unwrap();
        store.set_chats_run_here(plane, "local").unwrap();
        store.set_chats_run_on(plane, "gpu", Some("gpus")).unwrap();
    })
    .unwrap();
    let said = |workspace: Option<&str>| {
        let now = start_runs_on_at(config.path(), plane, workspace).unwrap();
        (now.pool, now.level, now.at_root)
    };
    assert_eq!(
        said(Some("app")),
        (Some("builds".to_owned()), RunsOnLevel::Project, false)
    );
    assert_eq!(said(Some("local")), (None, RunsOnLevel::Workspace, false));
    assert_eq!(
        said(Some("gpu")),
        (Some("gpus".to_owned()), RunsOnLevel::Workspace, false)
    );
    assert_eq!(said(None), (None, RunsOnLevel::ThisMachine, true));

    let nothing_named = tempfile::tempdir().unwrap();
    let fresh = start_runs_on_at(nothing_named.path(), plane, Some("app")).unwrap();
    assert_eq!(
        (fresh.pool, fresh.level, fresh.pools),
        (None, RunsOnLevel::ThisMachine, Vec::<String>::new())
    );
}

#[test]
fn a_projects_mark_goes_once_its_last_workspace_following_its_pool_runs_here() {
    let _marks = crate::notheld::rechecking();
    let config = tempfile::tempdir().unwrap();
    let plane = config.path().join("shop");
    std::fs::create_dir_all(plane.join("workspaces").join("app")).unwrap();
    purlis_core::runners::record_pool(
        config.path(),
        &purlis_core::runners::Pool::new(
            "builds",
            purlis_core::dockerpool::Image::pinned(IMAGE).unwrap(),
            purlis_core::runners::Set::default(),
        )
        .unwrap(),
    )
    .unwrap();
    purlis_core::machine::update(config.path(), |store| {
        store.remember(&plane, 1);
        store
            .set_project_chats_run_on(&plane, Some("builds"))
            .unwrap();
    })
    .unwrap();
    crate::notheld::not_held(&plane, "the runner is stopped");

    set_chats_run_on_at(config.path(), &plane, "app", None).unwrap();
    let marked = crate::notheld::now(Some(config.path()))
        .into_iter()
        .any(|one| std::path::Path::new(&one.root) == plane);
    crate::notheld::held(&plane);
    assert!(!marked, "nothing follows the project's pool now");
}

/// **Start chat's row knows where a workspace has run a chat** (#4591), so it can say a first
/// start on a pool, the project's or any other, before anything is sent there.
#[test]
fn where_a_new_chat_would_run_names_the_pools_its_workspace_has_run_on() {
    let config = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let plane = plane.path();
    // `app` and `new` each have a clone to send; `notes` has none.
    for workspace in ["app", "new"] {
        let clone = plane.join("workspaces").join(workspace).join("web");
        std::fs::create_dir_all(&clone).unwrap();
        let git = |args: &[&str]| {
            let ran = purlis_core::forklock::output(
                std::process::Command::new("git")
                    .arg("-C")
                    .arg(&clone)
                    .args(["-c", "user.email=t@e.invalid", "-c", "user.name=t"])
                    .args(["-c", "commit.gpgsign=false"])
                    .args(args),
            )
            .unwrap();
            assert!(ran.status.success(), "git {args:?}: {ran:?}");
        };
        git(&["init", "-q", "-b", "main", "."]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    }
    std::fs::create_dir_all(plane.join("workspaces").join("notes")).unwrap();
    for pool in ["builds", "gpus"] {
        purlis_core::runners::record_pool(
            config.path(),
            &purlis_core::runners::Pool::new(
                pool,
                purlis_core::dockerpool::Image::pinned(IMAGE).unwrap(),
                purlis_core::runners::Set::default(),
            )
            .unwrap(),
        )
        .unwrap();
    }
    purlis_core::machine::update(config.path(), |store| {
        store.remember(plane, 1);
        store
            .set_project_chats_run_on(plane, Some("builds"))
            .unwrap();
        store.keep_chat_on_pool(
            plane,
            1,
            purlis_core::machine::ChatOnPool {
                pool: "builds".to_owned(),
                workspace: "app".to_owned(),
                runner: None,
                rest: Default::default(),
            },
        );
    })
    .unwrap();
    let ran_on = |workspace| {
        start_runs_on_at(config.path(), plane, Some(workspace))
            .unwrap()
            .ran_on
    };
    assert_eq!(ran_on("app"), ["builds".to_owned()]);
    assert!(
        ran_on("new").is_empty(),
        "its first chat there is still to come"
    );
    assert_eq!(
        ran_on("notes"),
        ["builds".to_owned(), "gpus".to_owned()],
        "nothing of it is sent anywhere"
    );
    assert!(
        start_runs_on_at(config.path(), plane, None)
            .unwrap()
            .ran_on
            .is_empty()
    );
}

/// Writes `runners.json` under `config` with one pool, `remote`, on another machine over SSH.
#[cfg(unix)]
fn a_pool_on_another_machine(config: &std::path::Path) {
    a_pool_on_machine_with_runners(config, "build-box", serde_json::json!([]));
}

/// Writes `runners.json` under `config` with one pool, `remote`, on machine `host` over SSH, and
/// `runners` as kept.
#[cfg(unix)]
fn a_pool_on_machine_with_runners(
    config: &std::path::Path,
    host: &str,
    runners: serde_json::Value,
) {
    use std::os::unix::fs::PermissionsExt;
    let path = purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let pool = serde_json::json!({
        "name": "remote",
        "kind": "remote-docker",
        "image": IMAGE,
        "route": format!("ssh://me@{host}/var/run/docker.sock"),
        "pin": {
            "hostKey": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
            "engine": "engine-b",
        },
    });
    let text = serde_json::json!({ "version": 1, "pools": [pool], "runners": runners });
    std::fs::write(&path, text.to_string()).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(purlis_core::runners::pools(config).unwrap().len(), 1);
}

/// **Remove of a pool whose machine doesn't answer offers to forget it here**, and forgetting it
/// leaves no pool on this machine: nothing is sent there, so it works while the machine is gone.
#[cfg(unix)]
#[test]
fn a_pool_whose_machine_does_not_answer_is_offered_forgetting_and_forgotten_leaves_no_pool() {
    use purlis_core::sshroute::connect::Finding;
    let config = tempfile::tempdir().unwrap();
    a_pool_on_another_machine(config.path());
    let no_answer = Finding::NoAnswer {
        host: "build-box".into(),
        port: 22,
    };

    let came = unreachable_said("build-box", &no_answer);

    assert_eq!(
        came,
        PoolRemoval::Unreachable {
            why: "build-box didn't answer on port 22. Check that it's on and on this network, \
                  and connect your VPN if you use one."
                .into(),
            host: "build-box".into(),
        }
    );
    let left = forgotten_here(config.path(), "remote").expect("forgotten");
    assert!(
        purlis_core::runners::pools(config.path())
            .unwrap()
            .is_empty()
    );
    assert!(
        left.is_empty(),
        "no runner was kept, so nothing is said left: {left:?}"
    );
}

/// **Forget works in every state** (#7187, #7122): a machine that answered and refused, or whose
/// key or engine changed, is offered forgetting as one that doesn't answer is. Remove can
/// reach none of them, and a pool must never be stuck in the list.
#[cfg(unix)]
#[test]
fn a_pool_is_offered_forgetting_in_every_state_it_cannot_be_removed_from() {
    use purlis_core::sshroute::connect::Finding;
    let host = || "build-box".to_owned();
    for finding in [
        Finding::SignInRefused { host: host() },
        Finding::EngineSilent {
            host: host(),
            said: "no".into(),
        },
        Finding::ForwardingRefused { host: host() },
        Finding::NoEngine {
            host: host(),
            user: "me".into(),
        },
        Finding::EngineChanged {
            host: host(),
            pinned: "A".into(),
            now: "B".into(),
            podman: false,
        },
        Finding::NoSuchName { host: host() },
        Finding::NotMetThrough {
            host: host(),
            said: String::new(),
        },
    ] {
        assert!(
            matches!(
                unreachable_said("build-box", &finding),
                PoolRemoval::Unreachable { .. } | PoolRemoval::Refused { .. }
            ),
            "{finding:?}"
        );
    }
}

/// **Where the machine answers, Remove stays offered beside Forget** (#7187, the steward's
/// decision 3): a machine that answers and refuses can still be cleaned, as #7122 and #7139 had
/// it, so its Notice says so. One that does not answer, or whose key or engine changed, is not
/// contacted: Forget alone.
#[cfg(unix)]
#[test]
fn a_machine_that_answers_and_refuses_is_offered_remove_beside_forget_and_no_other_is() {
    use purlis_core::sshroute::connect::Finding;
    let host = || "build-box".to_owned();
    let answers = |finding: &Finding| match unreachable_said("build-box", finding) {
        PoolRemoval::Refused { .. } => true,
        PoolRemoval::Unreachable { .. } => false,
        other => panic!("not offered forgetting: {other:?}"),
    };
    for refused in [
        Finding::SignInRefused { host: host() },
        Finding::ForwardingRefused { host: host() },
        Finding::NoEngine {
            host: host(),
            user: "me".into(),
        },
    ] {
        assert!(answers(&refused), "{refused:?} answers");
    }
    for not_contacted in [
        Finding::NoAnswer {
            host: host(),
            port: 22,
        },
        // Docker that does not answer yet is Unreachable, and Remove has nothing to reach.
        Finding::EngineSilent {
            host: host(),
            said: "no".into(),
        },
        Finding::NoSuchName { host: host() },
        Finding::EngineChanged {
            host: host(),
            pinned: "A".into(),
            now: "B".into(),
            podman: false,
        },
    ] {
        assert!(
            !answers(&not_contacted),
            "{not_contacted:?} is not contacted"
        );
    }
}

/// **Forget's answer always names the machine and what stays on it** (#7873): a long host alias
/// and long runner, container and volume names never cut the machine's name, or the commands that
/// remove what stays there, out of what the window says.
#[cfg(unix)]
#[test]
fn a_long_forget_answer_still_names_the_machine_and_what_stays_on_it() {
    let config = tempfile::tempdir().unwrap();
    // A machine's name as long as a route holds one.
    let host = format!("build-box.{}.example", "n".repeat(235));
    assert_eq!(host.len(), 253);
    let runner = format!("remote-{}", "r".repeat(40));
    let volume = format!("purlis-runner-{}-home", "v".repeat(80));
    let container = "e".repeat(64);
    a_pool_on_machine_with_runners(
        config.path(),
        &host,
        serde_json::json!([{
            "name": runner, "of": "remote", "pool": "docker", "container": container,
            "image": IMAGE, "user": "10001:10001", "home": "/home/purlis", "home_volume": volume,
            "device": "01JB0RUNNER0000000000000000", "key": "12".repeat(32), "paired": 1,
        }]),
    );
    assert_eq!(purlis_core::runners::read(config.path()).unwrap().len(), 1);

    let said = stays_said(&forgotten_here(config.path(), "remote").expect("forgotten"))
        .expect("a runner was kept, so what stays is said");

    assert!(said.contains(&format!("stay on {host}")), "{said}");
    assert!(said.contains(&format!("run this on {host}")), "{said}");
    assert!(
        said.contains(&format!(
            "docker container rm --force {container} && docker volume rm --force {volume}"
        )),
        "{said}"
    );
    assert!(!said.contains('…'), "nothing of it is cut: {said}");
}

/// **Each part of Forget's answer is still shown safely on its own** (#2052, #7873): a line end
/// is a space, a hidden character is dropped, an address's user is hidden, and a part longer
/// than any purlis keeps is cut, while the rest of the answer still stands.
#[test]
fn each_part_of_a_forget_answer_is_shown_safely_on_its_own() {
    let left = purlis_core::pools::LeftThere {
        runner: "night\nshift\u{202E}".to_owned(),
        container: "c".repeat(MOST_PART_SHOWN * 2),
        volume: "purlis-runner-v-home".to_owned(),
        host: "ssh://me:secret@build-box".to_owned(),
    };

    let said = stays_said(&[left]).expect("one runner stays");

    assert!(
        said.starts_with("Runner night shift's container "),
        "{said}"
    );
    assert!(!said.contains('\u{202E}') && !said.contains('\n'), "{said}");
    assert!(!said.contains("secret"), "{said}");
    assert!(
        said.contains(&format!("{}…", "c".repeat(MOST_PART_SHOWN))),
        "{said}"
    );
    assert!(!said.contains(&"c".repeat(MOST_PART_SHOWN + 1)), "{said}");
    assert!(
        said.contains("docker volume rm --force purlis-runner-v-home"),
        "{said}"
    );
}

/// Both ways of forgetting a pool without its machine come through `let_go_of` (#9677): what a
/// chat was let do on a pool of that name ends there.
#[cfg(unix)]
#[test]
fn a_pool_let_go_of_ends_what_chats_were_let_do_on_it() {
    let config = tempfile::tempdir().unwrap();
    let held = crate::runnerdispatches::RunnerDispatches::default();
    held.let_chat_use(4, "forgotten-here");
    assert!(held.chat_may_use(4, "forgotten-here"));

    let_go_of(config.path(), "forgotten-here");

    assert!(!held.chat_may_use(4, "forgotten-here"));
}

/// **A pool asked to build code says so on its row** (#9610), and one of the runner image says
/// nothing, as before.
#[test]
fn a_pool_that_builds_code_says_so_on_its_row() {
    let builds = pool_of(&PoolAdding {
        image_kind: Some(PoolImageKind::DevLane),
        ..adding("builds")
    })
    .unwrap();
    let row_of = |pool: &Pool| row(pool, &std::collections::BTreeSet::new()).image_kind;
    assert_eq!(row_of(&builds), Some(PoolImageKind::DevLane));
    let chats = pool_of(&adding("chats")).unwrap();
    assert_eq!(row_of(&chats), None);
}

/// **A pool's row says where the change of its runner has got to, and how it ended** (#10241),
/// for as long as the app runs: a download that outlasts the window's wait still ends on the row.
#[cfg(unix)]
#[test]
fn a_pools_row_says_where_the_change_of_its_runner_has_got_to() {
    use crate::poolchange::{Changing, PoolChangeAt, Told};
    let config = tempfile::tempdir().unwrap();
    let pool = pool_of(&adding("builds")).unwrap();
    purlis_core::runners::record_pool(config.path(), &pool).unwrap();
    let at = || {
        let shown = pools_on(config.path()).unwrap();
        shown.pools[0].changing.clone().map(|one| one.at)
    };
    assert_eq!(at(), None);

    let kind = PoolImageKind::DevLane;
    let changing = Changing::begin(config.path(), "builds", kind, Told::Row).unwrap();
    assert_eq!(at(), Some(PoolChangeAt::Pulling));
    changing.making();
    assert_eq!(at(), Some(PoolChangeAt::Making));
    changing.ended(Ok(()));
    drop(changing);
    assert_eq!(at(), Some(PoolChangeAt::Done));
}

/// purlis's image that builds code, as a pool is changed to it.
#[cfg(unix)]
const BUILDS: &str = "ghcr.io/purlis/purlis-runner@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// A machine in `config` that keeps the pool `pool`, of the image that runs chats, whose runner
/// of its name the profile `claude` was chosen for. Its `docker` logs what it is asked, removes what
/// it is asked to, and makes one runner of [`BUILDS`], which it prints as it was made.
#[cfg(unix)]
fn a_machine_that_makes_a_runner_that_builds(config: &std::path::Path, pool: &str) -> Machine {
    a_machine_that_makes_a_runner_of(config, pool, BUILDS, 1024)
}

/// [`a_machine_that_makes_a_runner_that_builds`], the runner it makes of `image`, held to `pids`
/// processes, whatever name it is given.
#[cfg(unix)]
fn a_machine_that_makes_a_runner_of(
    config: &std::path::Path,
    pool: &str,
    image: &str,
    pids: u32,
) -> Machine {
    use purlis_core::dockerpool::{
        ContainerId, Docker, Image, Made, Runner, SECCOMP_PROFILE, User, device_tag,
    };
    use purlis_core::runners;
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    use std::os::unix::fs::PermissionsExt;

    let docker = config.join("docker");
    let machine = Machine {
        config: config.to_path_buf(),
        docker: Docker::at(docker.clone()).with_settings_in(config.join("docker-settings")),
        keyring: std::sync::Arc::new(purlis_core::secrets::keyring::FileStore::at(
            config.join("keyring.json"),
        )),
    };
    let ours = machine.desktop_made().unwrap().pinned();
    let answers = |device: &str| Pinned {
        device: device.into(),
        key: LinkKey::generate().unwrap().public(),
    };

    // The name it is made by, which the script puts in: one made again draws its own.
    let successor = "SUCCESSOR";
    let container = format!("purlis-runner-{successor}-{}", device_tag(&ours.device));
    let profile: serde_json::Value = serde_json::from_str(SECCOMP_PROFILE).unwrap();
    let made = serde_json::json!([{
        "Id": "c".repeat(64),
        "Name": format!("/{container}"),
        "State": { "Running": true },
        "Image": image.rsplit_once('@').unwrap().1,
        "AppArmorProfile": "", "ProcessLabel": "", "MountLabel": "",
        "HostConfig": {
            "Privileged": false,
            "SecurityOpt": ["no-new-privileges", format!("seccomp={profile}")],
            "CapAdd": null, "CapDrop": ["ALL"], "NetworkMode": "bridge", "PidMode": "",
            "IpcMode": "private", "UTSMode": "", "UsernsMode": "", "CgroupnsMode": "private",
            "Devices": [], "DeviceRequests": null, "Binds": null, "VolumesFrom": null,
            "ReadonlyRootfs": true,
            "Tmpfs": { "/tmp": "rw,nosuid,nodev,noexec,size=1024m" },
            "NanoCpus": 2_000_000_000u64, "Memory": 4_294_967_296u64,
            "MemorySwap": 4_294_967_296u64, "PidsLimit": pids, "OomKillDisable": null,
            "Runtime": "runc", "PortBindings": {}, "PublishAllPorts": false
        },
        "NetworkSettings": { "Networks": { "bridge": {} } },
        "Mounts": [{
            "Type": "volume", "Name": format!("{container}-home"),
            "Destination": "/home/purlis", "Driver": "local", "RW": true
        }],
        "Config": {
            "User": "10001:10001", "Image": image, "Labels": { "purlis.runner": successor }
        }
    }]);
    std::fs::write(config.join("made.json"), made.to_string()).unwrap();
    let paired = purlis_core::runnerlink::to_line(&answers("01JB0RUNNER0000000000000001"));
    std::fs::write(config.join("paired"), format!("{paired}\n")).unwrap();
    let id = "c".repeat(64);
    let script = r#"#!/bin/sh
echo "$*" >> 'AT/log'
case "$*" in *_no-namespaces*)
  prev=; for a in "$@"; do [ "$prev" = --cidfile ] && echo MADE > "$a"; prev=$a; done; exit 0 ;;
esac
for last in "$@"; do :; done
case "$1 $2" in
'run --detach') for a in "$@"; do case $a in purlis.runner=*) echo "${a#purlis.runner=}" > 'AT/name' ;; esac; done
  echo MADE ;;
'run --rm') case "$*" in *' --version') echo 'purlis 0.5.1 (release profile)' ;; *'-read '*) echo 'conversations 0 0 0' ;; esac ;;
'container inspect') [ "$last" = MADE ] && sed "s/SUCCESSOR/$(cat 'AT/name')/g" 'AT/made.json' ;;
'container ls') for a in "$@"; do case $a in id=*) echo "${a#id=}" ;; esac; done ;;
'image inspect') echo '[{"Os":"linux","Config":{"User":"10001:10001","Env":["HOME=/home/purlis"],"Entrypoint":["tini","--"],"Cmd":["purlis","serve"]}}]' ;;
'info --format') case "$*" in *.ID*) echo engine-a ;;
  *) echo '["name=seccomp,profile=builtin","name=cgroupns"]' ;; esac ;;
'volume inspect') echo "[{\"Name\":\"$last\",\"Driver\":\"local\",\"Options\":null,\"Labels\":null,\"CreatedAt\":\"2026-12-25T00:00:00Z\"}]" ;;
'exec '*) case "$*" in *--pair*) cat > /dev/null; cat 'AT/paired' ;;
  *--version*) cat 'AT/version' 2> /dev/null || exit 1 ;; *) exit 1 ;; esac ;;
esac
exit 0
"#;
    let script = script
        .replace("AT/", &format!("{}/", config.display()))
        .replace("MADE", &id);
    std::fs::write(&docker, script).unwrap();
    std::fs::set_permissions(&docker, std::fs::Permissions::from_mode(0o755)).unwrap();

    runners::record_pool(config, &pool_of(&adding(pool)).unwrap()).unwrap();
    let locked = runners::lock(config);
    let old = Made {
        container: ContainerId::new(&"a".repeat(64)).unwrap(),
        runner: Runner::new(
            pool,
            Image::pinned(IMAGE).unwrap(),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    };
    let device = answers("01JB0RUNNER0000000000000000");
    runners::keep_for_its_pool(config, pool, &old, &device, &ours, &locked).unwrap();
    // Made since the mark (ruled 2026-11-08), so its sign-ins may be carried.
    runners::note_locked(
        config,
        pool,
        |kept| {
            kept.engine = Some("engine-a".to_owned());
            kept.home_created = Some("2026-12-24T00:00:00Z".to_owned());
        },
        &locked,
    )
    .unwrap();
    drop(locked);
    runners::set_pool_profiles(config, pool, Some(vec!["claude".to_owned()])).unwrap();
    machine
}

/// Changes the pool `pool` to the image that builds code, its old runner saying `chats` run on
/// it: the runners kept since, and what docker was asked.
#[cfg(unix)]
fn changed_to_build(
    machine: &Machine,
    pool: &str,
    chats: u32,
) -> (Vec<purlis_core::runners::Kept>, String) {
    use crate::poolchange::{Changing, Told};
    let kind = PoolImageKind::DevLane;
    let changing = Changing::begin(&machine.config, pool, kind, Told::Row).unwrap();
    change_kind_on(
        machine,
        pool,
        kind,
        BUILDS,
        &changing,
        &|_| Ok(chats),
        &|_| Ok(Vec::new()),
        &|_| Ok(None),
    )
    .unwrap();
    let log = std::fs::read_to_string(machine.config.join("log")).unwrap();
    (purlis_core::runners::read(&machine.config).unwrap(), log)
}

/// **A pool whose image is changed keeps its sign-ins** (#10410): once the change is said to be
/// done, the old runner, which no chat runs on, has drained, its sign-ins carried to the new one.
/// It was left to the next look, up to five minutes away, and a chat started before that was
/// refused as not signed in.
#[cfg(unix)]
#[test]
fn a_pool_whose_image_is_changed_keeps_its_sign_ins() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_that_makes_a_runner_that_builds(config.path(), "builds");

    let (kept, log) = changed_to_build(&machine, "builds", 0);

    let names: Vec<&str> = kept.iter().map(|one| one.name()).collect();
    assert_eq!(names, ["builds-fedcba98"], "the old runner went: {log}");
    let carried = log.find("-copy ").unwrap_or_else(|| panic!("{log}"));
    let gone = format!("container rm --force --volumes {}", "a".repeat(64));
    assert!(carried < log.find(&gone).expect("removed"), "{log}");
    assert!(kept[0].sign_in_again.is_empty(), "{kept:?}");
}

/// **A pool moved to a team's own image keeps its sign-ins too** (#10265, #10410): its old runner,
/// which no chat runs on, has drained once the change is done, as with purlis's own images.
#[cfg(unix)]
#[test]
fn a_pool_moved_to_a_teams_own_image_keeps_its_sign_ins() {
    use crate::poolchange::{Changing, Told};
    const TEAMS: &str = "registry.example.com/team/runner@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_that_makes_a_runner_of(config.path(), "teams", TEAMS, 1024);
    let changing =
        Changing::begin(&machine.config, "teams", PoolImageKind::Runner, Told::Row).unwrap();

    own_image_on(
        &machine,
        "teams",
        &teams_image(TEAMS).unwrap(),
        &changing,
        &|_| Ok(0),
        &|_| Ok(Vec::new()),
        &|_| Ok(None),
    )
    .unwrap();

    let log = std::fs::read_to_string(machine.config.join("log")).unwrap();
    let kept = purlis_core::runners::read(&machine.config).unwrap();
    assert_eq!(kept.len(), 1, "the old runner went: {log}");
    assert_eq!(kept[0].made.runner.image().as_str(), TEAMS);
    assert!(log.contains("-copy "), "its sign-ins were carried: {log}");
    assert!(kept[0].sign_in_again.is_empty(), "{kept:?}");
}

/// **The line that signs a profile out in a shell ends the Notice that asks to sign it in again**
/// (#10438), once it is ready, and only of that profile.
#[cfg(unix)]
#[test]
fn a_sign_out_line_ends_the_notice_to_sign_in_again() {
    use crate::poolchange::{Changing, Told};
    // An image of this test's own: a runner's version is kept by its container and its image.
    const OWN: &str = "registry.example.com/team/runner@sha256:0f1e2d3c4b5a69780f1e2d3c4b5a69780f1e2d3c4b5a69780f1e2d3c4b5a6978";
    let config = tempfile::tempdir().unwrap();
    let pool = "sign-out-line";
    let machine = a_machine_that_makes_a_runner_of(config.path(), pool, OWN, 1024);
    let changing =
        Changing::begin(&machine.config, pool, PoolImageKind::Runner, Told::Row).unwrap();
    own_image_on(
        &machine,
        pool,
        &teams_image(OWN).unwrap(),
        &changing,
        &|_| Ok(0),
        &|_| Ok(Vec::new()),
        &|_| Ok(None),
    )
    .unwrap();
    for name in ["claude", "spare"] {
        crate::signinsended::refused_on(pool, name);
    }
    let named = || crate::signinsended::on([(pool, None)]).remove(pool);
    let engine = config.path().join("docker.sock");
    let line = || {
        let runner = purlis_core::runners::runner_for(config.path(), pool).unwrap();
        crate::poolprofiles::sign_out_line_on(&machine, &engine, runner, "claude")
    };

    line().expect_err("no line for a runner whose version cannot be read");
    assert_eq!(named().unwrap(), ["claude", "spare"], "no line was ready");

    let ours = crate::runnerlinks::desktop_version();
    let ours = format!("purlis {ours} (release profile)\n");
    std::fs::write(config.path().join("version"), ours).unwrap();
    let line = line().unwrap();
    assert!(line.contains("sign-out"), "{line}");
    assert_eq!(named().unwrap(), ["spare"]);
}

/// **A sign-in is never on two runners** (#4055, ADR 0095): while a chat runs on the old runner, a
/// change of image carries nothing, and the new runner names the profile to sign in again.
#[cfg(unix)]
#[test]
fn a_pool_whose_image_is_changed_while_a_chat_runs_names_the_profiles_to_sign_in_again() {
    let config = tempfile::tempdir().unwrap();
    let machine = a_machine_that_makes_a_runner_that_builds(config.path(), "builds");

    let (kept, log) = changed_to_build(&machine, "builds", 1);

    assert_eq!(kept.len(), 2, "the old runner keeps its chat: {kept:?}");
    assert!(!log.contains("-copy "), "{log}");
    let new = kept.iter().find(|one| !one.draining).unwrap();
    assert_eq!(new.sign_in_again, ["claude"]);
}

/// **A change of image never ends a sign-in the window drives** (#10410): it runs on the old
/// runner, which does not count it as a chat, so the runner stays until it ends.
#[cfg(unix)]
#[test]
fn a_pool_whose_image_is_changed_during_a_sign_in_keeps_the_runner_it_runs_on() {
    let config = tempfile::tempdir().unwrap();
    let pool = "signing-in";
    let machine = a_machine_that_makes_a_runner_that_builds(config.path(), pool);
    crate::poolprofiles::a_sign_in_held_on(pool);

    let (kept, log) = changed_to_build(&machine, pool, 0);
    crate::poolprofiles::cancel_sign_ins_on(pool);

    assert_eq!(kept.len(), 2, "the runner it runs on stays: {kept:?}");
    assert!(!log.contains("-copy "), "{log}");
}

/// What a test says a press leaves: the pool's old runner gone, its sign-ins carried to the new one
/// first, and nothing to sign in again.
#[cfg(unix)]
fn its_sign_ins_followed(machine: &Machine) {
    let log = std::fs::read_to_string(machine.config.join("log")).unwrap();
    let kept = purlis_core::runners::read(&machine.config).unwrap();
    assert_eq!(kept.len(), 1, "the old runner went: {kept:?}\n{log}");
    assert!(!kept[0].draining, "{kept:?}");
    let carried = log.find("-copy ").unwrap_or_else(|| panic!("{log}"));
    let gone = format!("container rm --force --volumes {}", "a".repeat(64));
    assert!(carried < log.find(&gone).expect("removed"), "{log}");
    assert!(kept[0].sign_in_again.is_empty(), "{kept:?}");
}

/// The pool's old runner stays, with its sign-ins, and the new one names them to sign in again.
#[cfg(unix)]
fn its_old_runner_keeps_its_sign_ins(machine: &Machine) {
    let log = std::fs::read_to_string(machine.config.join("log")).unwrap();
    let kept = purlis_core::runners::read(&machine.config).unwrap();
    assert_eq!(kept.len(), 2, "the old runner stays: {kept:?}");
    assert!(!log.contains("-copy "), "{log}");
    let new = kept.iter().find(|one| !one.draining).unwrap();
    assert_eq!(new.sign_in_again, ["claude"]);
}

/// **Update runner keeps a pool's sign-ins** (#10425): once it is done, an old runner nothing runs
/// on has drained, its sign-ins on the new one. They waited for the next look, up to five minutes.
#[cfg(unix)]
#[test]
fn update_runner_keeps_an_idle_pools_sign_ins_and_leaves_a_busy_ones_where_they_are() {
    use crate::poolchange::{Changing, Told};
    let kind = purlis_core::runnerimage::Kind::Runner;
    for chats in [0, 1] {
        let config = tempfile::tempdir().unwrap();
        let machine = a_machine_that_makes_a_runner_of(config.path(), "updated", BUILDS, 1024);
        let changing =
            Changing::begin(config.path(), "updated", kind.into(), Told::Caller).unwrap();

        crate::poolsetuptab::move_on(
            &machine,
            "updated",
            kind,
            &purlis_core::dockerpool::Image::pinned(BUILDS).unwrap(),
            &changing,
            &|_| Ok(chats),
            &|_| Ok(Vec::new()),
            &|_| Ok(None),
        )
        .unwrap();

        if chats == 0 {
            its_sign_ins_followed(&machine);
        } else {
            its_old_runner_keeps_its_sign_ins(&machine);
        }
    }
}

/// **Replace runner keeps a pool's sign-ins** (#10425), as Update runner does.
#[cfg(unix)]
#[test]
fn replace_runner_keeps_an_idle_pools_sign_ins_and_leaves_a_busy_ones_where_they_are() {
    for chats in [0, 1] {
        let config = tempfile::tempdir().unwrap();
        let machine = a_machine_that_makes_a_runner_of(config.path(), "replaced", IMAGE, 2048);
        let more = purlis_core::poollimits::LimitId::Processes;
        purlis_core::runners::set_pool_limit(config.path(), "replaced", more, Some(2048)).unwrap();

        replace_on(
            &machine,
            "replaced",
            &|_| Ok(chats),
            &|_| Ok(Vec::new()),
            &|_| Ok(None),
        )
        .unwrap();

        if chats == 0 {
            its_sign_ins_followed(&machine);
        } else {
            its_old_runner_keeps_its_sign_ins(&machine);
        }
    }
}

/// **No change of a pool's runner ends a sign-in done in a terminal** (#10428): it runs on the old
/// runner, which stays until it ends. A tab left open after it keeps nothing: the look after its
/// end carries the sign-ins and removes the runner.
#[cfg(unix)]
#[test]
fn a_pool_whose_image_is_changed_during_a_sign_in_in_a_terminal_keeps_the_runner_it_runs_on() {
    let config = tempfile::tempdir().unwrap();
    let pool = "in-a-terminal";
    let machine = a_machine_that_makes_a_runner_that_builds(config.path(), pool);
    let running = purlis_core::terminalsignins::begin(config.path(), pool).unwrap();

    changed_to_build(&machine, pool, 0);
    its_old_runner_keeps_its_sign_ins(&machine);

    drop(running);
    crate::poolfollow::drain_pool(&machine, pool, &|_| Ok(0), &|_| Ok(Vec::new()), &|_| {
        Ok(None)
    });
    its_sign_ins_followed(&machine);
}

/// **One Notice for a pool, whatever it has to say** (#10438): its new runner's profiles and those
/// whose sign-in ended there, a profile named once.
#[test]
fn a_pools_profiles_to_sign_in_again_are_one_answer() {
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|&n| n.to_owned()).collect() };
    let answer = super::sign_in_again(
        vec![("builds".to_owned(), names(&["claude"]))],
        [
            ("builds".to_owned(), names(&["claude", "work"])),
            ("team".to_owned(), names(&["work"])),
        ]
        .into(),
    );
    let said: Vec<_> = answer
        .into_iter()
        .map(|one| (one.pool, one.profiles, one.ended))
        .collect();
    assert_eq!(
        said,
        [
            ("builds".to_owned(), names(&["claude"]), names(&["work"])),
            ("team".to_owned(), Vec::new(), names(&["work"])),
        ]
    );
}

/// **A native SSH host's ended sign-in is named as any pool's is** (#10438), beside a Docker pool's.
#[test]
fn a_native_host_is_among_the_pools_whose_ended_sign_ins_are_named() {
    use purlis_core::runners::{HostPool, Pool, Set};
    use purlis_core::sshroute::{HostKey, Route};
    let host = HostPool::new(
        "box",
        Route::parse("ssh://ada@build-box").unwrap(),
        HostKey::parse(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK0wmN/Cr3JXqmLW7u+g9pTh+wyqDHpSQEIQczXkVx9q",
        )
        .unwrap(),
    )
    .unwrap();
    let image = purlis_core::dockerpool::Image::pinned(&format!(
        "localhost/runner@sha256:{}",
        "a".repeat(64)
    ))
    .unwrap();
    let docker = Pool::new("builds", image, Set::default()).unwrap();
    let (docker, hosts) = ([docker], [host]);
    let names: Vec<&str> = super::kept_pools(&docker, &[], &hosts)
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["builds", "box"]);
}
