// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_session_protocol::hostlink::LinkKey;

use super::super::{Reached, lock, pool_names, pool_runner_paired, runner_of};
use super::*;

pub(crate) fn a_host_key() -> HostKey {
    HostKey::parse(
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK0wmN/Cr3JXqmLW7u+g9pTh+wyqDHpSQEIQczXkVx9q",
    )
    .unwrap()
}

pub(crate) fn a_pool(name: &str) -> HostPool {
    let route = Route::parse("ssh://ada@build-box:2222").unwrap();
    HostPool::new(name, route, a_host_key()).unwrap()
}

pub(crate) fn a_runner(name: &str) -> HostKept {
    HostKept {
        name: name.to_owned(),
        version: "1.2.3".into(),
        binary: "/home/ada/.config/purlis/server/1.2.3/purlis".into(),
        pinned: Pinned {
            device: ulid::Ulid::generate().to_string(),
            key: LinkKey::generate().unwrap().public(),
        },
        paired: 1_800_000_000,
        landlock: None,
    }
}

pub(crate) fn a_desktop() -> Pinned {
    Pinned {
        device: "01JA0DESKT0P00000000000000".into(),
        key: LinkKey::generate().unwrap().public(),
    }
}

fn keep(config: &Path, pool: &HostPool, kept: &HostKept) -> Result<(), Refused> {
    keep_host_locked(config, pool, kept, &a_desktop(), &lock(config))
}

#[test]
fn a_native_host_is_kept_and_its_name_reaches_its_runner() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let (pool, kept) = (a_pool("box"), a_runner("box"));
    keep(config.path(), &pool, &kept).unwrap();
    assert_eq!(
        host_pools(config.path()).unwrap(),
        std::slice::from_ref(&pool)
    );
    assert_eq!(
        runner_of(config.path(), "box").unwrap(),
        Reached::Host(pool, kept)
    );
    assert_eq!(pool_names(config.path()).unwrap(), ["box"]);
    assert!(pool_runner_paired(config.path(), "box"));
}

#[test]
fn a_key_file_and_chosen_profiles_are_read_back_as_they_were_kept() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let route = Route::parse("ssh://build-box")
        .unwrap()
        .with_identity(Path::new("/home/ada/.ssh/box"))
        .unwrap();
    let mut pool = HostPool::new("box", route, a_host_key()).unwrap();
    pool.profiles = Some(vec!["work".into()]);
    keep(config.path(), &pool, &a_runner("box")).unwrap();
    assert_eq!(host_pools(config.path()).unwrap(), [pool]);
}

#[test]
fn a_name_another_pool_has_is_refused_and_what_is_kept_stays() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let first = a_runner("box");
    keep(config.path(), &a_pool("box"), &first).unwrap();
    assert!(keep(config.path(), &a_pool("box"), &a_runner("box")).is_err());
    assert!(name_free(config.path(), "box").is_err());
    assert_eq!(host_runners(config.path()).unwrap(), [first]);
}

#[test]
fn a_machine_that_is_a_pool_already_is_not_added_under_a_second_name() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let first = a_runner("box");
    keep(config.path(), &a_pool("box"), &first).unwrap();
    let again = HostKept {
        name: "again".into(),
        ..first
    };
    let why = keep(config.path(), &a_pool("again"), &again).unwrap_err();
    assert!(why.to_string().contains("already pool box"), "{why}");
}

#[test]
fn a_removed_pool_takes_its_runner_with_it() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    keep(config.path(), &a_pool("box"), &a_runner("box")).unwrap();
    super::super::forget_pool_locked(config.path(), "box", &lock(config.path())).unwrap();
    assert!(host_pools(config.path()).unwrap().is_empty());
    assert!(host_runners(config.path()).unwrap().is_empty());
}

/// `kept`'s machine with version `version` beside it.
fn at_version(kept: &HostKept, version: &str) -> HostKept {
    HostKept {
        version: version.into(),
        binary: format!("/home/ada/.config/purlis/server/{version}/purlis"),
        ..kept.clone()
    }
}

fn move_to(config: &Path, was: &HostKept, now: &HostKept) -> Result<(), Refused> {
    move_host_locked(config, was, now, &lock(config))
}

#[test]
fn a_moved_pool_reaches_its_new_version_and_its_old_one_by_that_runners_own_name() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let (pool, old) = (a_pool("box"), a_runner("box"));
    keep(config, &pool, &old).unwrap();
    let new = at_version(&old, "1.2.4");
    move_to(config, &old, &new).unwrap();

    assert_eq!(host_runners(config).unwrap(), std::slice::from_ref(&new));
    assert_eq!(host_draining(config).unwrap(), std::slice::from_ref(&old));
    let reached = |name: &str| host_runner_for(config, name).unwrap().unwrap().1;
    assert_eq!(reached("box"), new);
    assert_eq!(reached(&format!("box/{}", old.runner_name())), old);
    assert_eq!(reached(&format!("box/{}", new.runner_name())), new);
    assert_ne!(old.runner_name(), new.runner_name(), "one key, two names");
    let named = |kept: &HostKept| format!("box/{}@", kept.runner_name());
    for kept in [&old, &new] {
        assert!(
            kept.reached().starts_with(&named(kept)),
            "as its links report"
        );
    }

    let stands = |kept: &HostKept| host_runner_stands(config, "box", &kept.runner_name());
    assert_eq!(stands(&new), Some(Stands::TakesChats));
    assert_eq!(stands(&old), Some(Stands::Draining));
    forget_drained_host(config, &old).unwrap();
    assert_eq!(stands(&old), Some(Stands::LetGoOf));
    assert_eq!(host_runner_stands(config, "other", "any"), None);
    assert!(host_runner_for(config, &format!("box/{}", old.runner_name())).is_err());
    assert_eq!(reached("box"), new, "the pool stays on its new version");
}

#[test]
fn a_move_that_lost_its_place_or_met_another_machine_changes_nothing() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let old = a_runner("box");
    keep(config, &a_pool("box"), &old).unwrap();
    let new = at_version(&old, "1.2.4");
    let elsewhere = HostKept {
        pinned: a_runner("box").pinned,
        ..new.clone()
    };
    let why = move_to(config, &old, &elsewhere).unwrap_err().to_string();
    assert!(why.contains("another one"), "{why}");
    assert!(move_to(config, &old, &old).is_err(), "to itself");
    assert_eq!(host_runners(config).unwrap(), std::slice::from_ref(&old));

    move_to(config, &old, &new).unwrap();
    // Another look found the pool on the old version before the move.
    assert!(move_to(config, &old, &at_version(&old, "1.2.5")).is_err());
    // Back to a version that still drains there.
    assert!(move_to(config, &new, &old).is_err());
    assert_eq!(host_runners(config).unwrap(), [new]);
    assert_eq!(host_draining(config).unwrap(), [old]);
}

#[test]
fn a_removed_pool_takes_its_draining_runners_with_it() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let old = a_runner("box");
    keep(config, &a_pool("box"), &old).unwrap();
    move_to(config, &old, &at_version(&old, "1.2.4")).unwrap();
    super::super::forget_pool_locked(config, "box", &lock(config)).unwrap();
    assert!(host_draining(config).unwrap().is_empty());
}

#[test]
fn a_draining_row_is_read_only_as_it_is_written() {
    let row = draining_to_row(&a_runner("box"));
    assert!(runner_from_row(&row).is_some());
    assert_eq!(row_drains(&row), Some(true));
    for said in [serde_json::json!(false), serde_json::json!("true")] {
        let mut row = row.clone();
        row["draining"] = said;
        assert!(runner_from_row(&row).is_none(), "{row}");
    }
}

#[test]
fn a_row_whose_binary_could_mean_more_to_a_shell_is_not_read() {
    let row = runner_to_row(&a_runner("box"));
    assert!(runner_from_row(&row).is_some());
    for binary in [
        "/home/ada/server/1.2.3/purlis;id",
        "/home/ada/$(id)/server/1.2.3/purlis",
        "/usr/bin/purlis",
        "server/1.2.3/purlis",
    ] {
        let mut row = row.clone();
        row["binary"] = binary.into();
        assert!(runner_from_row(&row).is_none(), "{binary}");
    }
}

/// #10268: an older Landlock is kept only where there is one, so a pool on a newer kernel is
/// written as every build before this one reads it.
#[test]
fn a_runner_keeps_the_older_landlock_its_machine_was_accepted_at() {
    let newer = runner_to_row(&a_runner("box"));
    assert!(newer.get("landlock").is_none(), "{newer}");
    let mut older = a_runner("box");
    older.landlock = Some(Landlock::told(3));
    let row = runner_to_row(&older);
    assert_eq!(row["landlock"], 3);
    assert!(row.get("landlockNow").is_none(), "{row}");
    assert_eq!(runner_from_row(&row), Some(older.clone()));
    assert_eq!(
        runner_from_row(&draining_to_row(&older)),
        Some(older.clone())
    );
    // Its kernel read again since, as a link was made (#10424).
    for now in [Some(4), Some(6), None] {
        older.landlock = Some(Landlock { told: 3, now });
        let row = runner_to_row(&older);
        assert_eq!(
            (&row["landlock"], &row["landlockNow"]),
            (&3.into(), &now.into())
        );
        assert_eq!(runner_from_row(&row), Some(older.clone()));
        assert_eq!(
            runner_from_row(&draining_to_row(&older)),
            Some(older.clone())
        );
    }
    for not_one in [2.into(), 3.into(), 7.into(), "4".into(), false.into()] {
        let mut row = row.clone();
        row["landlockNow"] = not_one;
        assert!(runner_from_row(&row).is_none(), "{row}");
    }
    let mut told_none = newer.clone();
    told_none["landlockNow"] = 4.into();
    assert!(runner_from_row(&told_none).is_none(), "{told_none}");
    for not_one in [
        0.into(),
        6.into(),
        (-1).into(),
        "3".into(),
        serde_json::Value::Null,
    ] {
        let mut row = row.clone();
        row["landlock"] = not_one;
        assert!(runner_from_row(&row).is_none(), "{row}");
    }
}

/// Ruling 10 on #7180: the pool says which rules its machine's kernel leaves off, and never that
/// nothing holds in their place.
#[test]
fn a_pool_on_an_older_kernel_says_which_rules_are_off() {
    let said = |landlock| {
        let mut kept = a_runner("box");
        kept.landlock = landlock;
        kept.rules_off()
    };
    assert_eq!(said(None), None);
    let read_since = |now| {
        said(Some(Landlock {
            told: 3,
            now: Some(now),
        }))
    };
    assert_eq!(read_since(6), None, "its kernel has every rule now");
    assert_eq!(read_since(5), said(Some(Landlock::told(5))));
    let unknown = said(Some(Landlock { told: 3, now: None })).expect("it is never said to be on");
    assert!(
        unknown.starts_with("Some rules may be off: purlis could not read"),
        "{unknown}"
    );
    let said = |version: Option<i32>| said(version.map(Landlock::told));
    for version in 1..=3 {
        let said = said(Some(version)).unwrap();
        assert!(said.starts_with("Network rules are off: "), "{said}");
        assert!(said.contains("Linux 6.7. File rules still apply"), "{said}");
    }
    for version in 4..=5 {
        let said = said(Some(version)).unwrap();
        assert!(said.starts_with("Signal rules are off: "), "{said}");
        assert!(
            said.contains("File and network rules still apply"),
            "{said}"
        );
    }
}

/// #10424: the kernel is read again as a link is made, which an update of the purlis there may be
/// under way beside. Neither undoes the other.
#[test]
fn a_kernel_read_again_during_an_update_neither_stops_it_nor_undoes_it() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let mut was = a_runner("box");
    was.landlock = Some(Landlock::told(3));
    keep(config, &a_pool("box"), &was).unwrap();

    let kept = || crate::runners::host_runners(config).unwrap().remove(0);
    // Up, and back down as an older kernel is started again: what its host was told stays.
    for now in [Some(6), Some(3), None, Some(5)] {
        keep_landlock(config, &was, now).unwrap();
        assert_eq!(kept().landlock, Some(Landlock { told: 3, now }));
    }

    // The update began before that, so it holds the row as it was.
    let mut now = was.clone();
    now.version = "9.9.9".to_owned();
    now.binary = "/srv/ada/.config/purlis/server/9.9.9/purlis".to_owned();
    now.landlock = None;
    move_host_locked(config, &was, &now, &lock(config)).expect("the update goes on");
    assert_eq!(kept(), now);

    // And a reading of the version before it, come late, changes nothing.
    keep_landlock(config, &was, Some(5)).unwrap();
    assert_eq!(kept(), now);
}

#[test]
fn a_route_that_names_a_docker_socket_is_no_native_host() {
    let route = Route::parse("ssh://build-box/var/run/docker.sock").unwrap();
    assert!(HostPool::new("box", route, a_host_key()).is_err());
}

/// #10265: the machine is reached at another address, and only that changes. A runner that is not
/// the pool's any more changes nothing.
#[test]
fn a_native_host_is_reached_another_way_and_keeps_its_runner_and_profiles() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let (mut pool, kept) = (a_pool("box"), a_runner("box"));
    pool.profiles = Some(vec!["work".into()]);
    keep(config.path(), &pool, &kept).unwrap();
    let route = Route::parse("ssh://ada@10.0.0.7").unwrap();
    let moved = a_pool("box").reached_by(route, a_host_key()).unwrap();

    assert!(reach_at(config.path(), &moved, &a_runner("box")).is_err());
    assert_eq!(host_pools(config.path()).unwrap(), [pool]);

    reach_at(config.path(), &moved, &kept).unwrap();
    let read = host_pools(config.path()).unwrap().remove(0);
    assert_eq!(read.route().spelled(), "ssh://ada@10.0.0.7");
    assert_eq!(read.profiles(), Some(["work".to_owned()].as_slice()));
    assert_eq!(host_runners(config.path()).unwrap(), [kept]);
}

/// A config home keeping the native SSH host `box`, and its runner.
fn a_machine_with_box() -> (tempfile::TempDir, HostKept) {
    let config = tempfile::tempdir().unwrap();
    let kept = a_runner("box");
    keep(config.path(), &a_pool("box"), &kept).unwrap();
    (config, kept)
}

/// #10847: a native host holds the limits any pool has, set, read back from the file and reset.
#[test]
fn a_native_hosts_limit_is_set_read_back_and_reset() {
    use super::super::{chosen_limits_of, limits_held_of, set_pool_limit};
    use crate::poollimits::LimitId::{CodeSendTime, CodeSize};
    crate::unsteered!();
    let (machine, _) = a_machine_with_box();
    let config = machine.path();
    let in_force = |id| chosen_limits_of(config, "box").unwrap().in_force(id);

    set_pool_limit(config, "box", CodeSize, Some(1472)).unwrap();
    set_pool_limit(config, "box", CodeSendTime, Some(20)).unwrap();
    assert_eq!((in_force(CodeSize), in_force(CodeSendTime)), (1472, 20));

    set_pool_limit(config, "box", CodeSize, None).unwrap();
    let held = limits_held_of(config, "box").unwrap();
    assert_eq!(held.chosen.get(CodeSize), None);
    assert_eq!(held.chosen.get(CodeSendTime), Some(20));
}

/// #10847: a native host has no runner purlis makes and is claimed from no cluster, so it takes no
/// limit of either, and says why in words of its own.
#[test]
fn a_native_host_refuses_the_limits_only_another_kind_of_pool_has() {
    use super::super::{limits_held_of, set_pool_limit};
    use crate::poollimits::LimitId::{Cpus, Memory, VouchWait};
    crate::unsteered!();
    let (machine, _) = a_machine_with_box();
    for (id, value) in [(Cpus, 1500), (Memory, 8192), (VouchWait, 10)] {
        let why = set_pool_limit(machine.path(), "box", id, Some(value))
            .unwrap_err()
            .to_string();
        assert!(why.contains(id.limit().plain), "{why}");
        assert!(why.contains("box is a machine without Docker"), "{why}");
        let held = limits_held_of(machine.path(), "box").unwrap();
        assert_eq!(held.chosen.get(id), None, "{why}");
    }
}

/// #10847, as #4381 on the other kinds: a limit's bad value costs that limit alone, stays as it
/// was typed, and goes once the limit is set or reset.
#[test]
fn a_native_hosts_bad_value_in_the_file_costs_that_limit_alone() {
    use super::super::{limits_held_of, set_pool_limit};
    use crate::poollimits::LimitId::{CodeSendTime, CodeSize};
    crate::unsteered!();
    let (machine, kept) = a_machine_with_box();
    let config = machine.path();
    let path = crate::machine::dir(config).join(crate::machine::RUNNERS_FILE);
    let mut file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    file["pools"][0]["codeSize"] = "lots".into();
    file["pools"][0]["codeSendTime"] = 20.into();
    std::fs::write(&path, file.to_string()).unwrap();

    let held = limits_held_of(config, "box").unwrap();
    assert_eq!(held.chosen.get(CodeSendTime), Some(20));
    assert_eq!(held.refused.len(), 1);
    assert_eq!(held.refused[0].limit, CodeSize);
    assert_eq!(host_runners(config).unwrap(), [kept]);

    // Another limit's save writes the bad value back as it was typed.
    set_pool_limit(config, "box", CodeSendTime, Some(30)).unwrap();
    assert_eq!(limits_held_of(config, "box").unwrap().refused.len(), 1);
    set_pool_limit(config, "box", CodeSize, None).unwrap();
    assert!(limits_held_of(config, "box").unwrap().refused.is_empty());
}

/// #10847: the machine's new address (#10265) and a new version there (#10269) leave the limits
/// the person set as they are.
#[test]
fn a_native_hosts_limits_stay_as_it_is_reached_another_way_or_updated() {
    use super::super::{chosen_limits_of, set_pool_limit};
    use crate::poollimits::LimitId::CodeSize;
    crate::unsteered!();
    let (machine, kept) = a_machine_with_box();
    let config = machine.path();
    set_pool_limit(config, "box", CodeSize, Some(1472)).unwrap();

    let route = Route::parse("ssh://ada@10.0.0.7").unwrap();
    let moved = a_pool("box").reached_by(route, a_host_key()).unwrap();
    reach_at(config, &moved, &kept).unwrap();
    move_to(config, &kept, &at_version(&kept, "1.2.4")).unwrap();

    let chosen = chosen_limits_of(config, "box").unwrap();
    assert_eq!(chosen.get(CodeSize), Some(1472));
}

/// #10847: the link to a native host leaves this machine, as a remote Docker pool's does.
#[test]
fn a_native_hosts_link_leaves_this_machine() {
    crate::unsteered!();
    let (machine, _) = a_machine_with_box();
    let bearing = super::super::bearing(machine.path(), "box", "box").unwrap();
    assert!(super::super::leaves_this_machine(bearing.pool));
    for on_this_machine in ["docker", "none", "unknown"] {
        assert!(!super::super::leaves_this_machine(on_this_machine));
    }
}
