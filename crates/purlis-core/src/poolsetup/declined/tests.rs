// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::super::read_choices;
use super::*;

fn config() -> tempfile::TempDir {
    tempfile::tempdir().expect("a folder")
}

/// A native SSH host's name is taken as any pool's is (#10266).
#[test]
fn a_name_a_native_host_has_is_neither_free_nor_a_refused_pool() {
    use crate::runners::sshhost::{keep_host_locked, tests as hosts};
    let config = config();
    keep_host_locked(
        config.path(),
        &hosts::a_pool("box"),
        &hosts::a_runner("box"),
        &hosts::a_desktop(),
        &runners::lock(config.path()),
    )
    .expect("kept");
    super::super::choose_name(config.path(), Some("box")).expect("a name");
    assert!(!read_choices(config.path()).unwrap().name_free);
    let taken = Refused::Other("box is taken".to_owned());
    keep_unless_kept(config.path(), "box", "", &taken);
    assert!(read_choices(config.path()).unwrap().declined.is_none());
}

#[test]
fn a_failed_add_keeps_the_pool_refused_with_its_reason() {
    let config = config();
    let failed: Result<(), Refused> = Err(Refused::Other("the disk on lab is full".to_owned()));
    let answered = kept_after(config.path(), "lab", "ssh://sam@lab", failed, |()| true);
    assert!(answered.is_err(), "the refusal is handed back as it was");
    let kept = read_choices(config.path()).expect("choices");
    let status = status_of(kept.declined.as_ref(), "ssh://sam@lab").expect("the pool is kept");
    assert_eq!(status.pool, "lab");
    assert_eq!(
        status.state,
        PoolState::Refused {
            reason: "the disk on lab is full".to_owned()
        }
    );
}

#[test]
fn an_add_that_worked_forgets_the_refusal_of_that_pool_only() {
    let config = config();
    let _ = kept_after::<()>(
        config.path(),
        "lab",
        "ssh://sam@lab",
        Err(Refused::Other("no".to_owned())),
        |()| true,
    );
    kept_after(config.path(), "other", "ssh://sam@lab", Ok(()), |()| true).expect("ok");
    assert!(read_choices(config.path()).unwrap().declined.is_some());
    // An add that made nothing forgets nothing.
    kept_after(config.path(), "lab", "ssh://sam@lab", Ok(()), |()| false).expect("ok");
    assert!(read_choices(config.path()).unwrap().declined.is_some());
    kept_after(config.path(), "lab", "ssh://sam@lab", Ok(()), |()| true).expect("ok");
    assert!(read_choices(config.path()).unwrap().declined.is_none());
}

#[test]
fn the_state_is_spelled_as_the_status_bar_reads_it() {
    let said = serde_json::to_value(PoolStatus {
        pool: "lab".to_owned(),
        state: PoolState::Refused {
            reason: "no room".to_owned(),
        },
    })
    .unwrap();
    assert_eq!(
        said,
        serde_json::json!({"pool": "lab", "state": "refused", "reason": "no room"})
    );
    let said = serde_json::to_value(PoolStatus {
        pool: "lab".to_owned(),
        state: PoolState::HostKeyChanged,
    })
    .unwrap();
    assert_eq!(said["state"], "host-key-changed");
}

#[test]
fn a_long_reason_is_cut_not_kept_whole() {
    let config = config();
    let why = Refused::Other("x".repeat(5000));
    let _ = kept_after::<()>(config.path(), "lab", "", Err(why), |()| true);
    let kept = read_choices(config.path()).unwrap().declined.unwrap();
    assert!(kept.reason.chars().count() <= REASON_MOST);
}

#[test]
fn forget_kept_clears_whatever_refusal_is_kept() {
    let config = config();
    keep(config.path(), "lab", "", &Refused::Other("no".to_owned())).unwrap();
    forget_kept(config.path()).unwrap();
    assert!(read_choices(config.path()).unwrap().declined.is_none());
    // Nothing kept is nothing to do.
    forget_kept(config.path()).unwrap();
}

#[test]
fn making_pool_b_clears_nothing_of_pool_a() {
    let config = config();
    keep(
        config.path(),
        "a",
        "ssh://sam@lab",
        &Refused::Other("no room".to_owned()),
    )
    .unwrap();
    forget(config.path(), "b", "ssh://sam@lab").unwrap();
    let kept = read_choices(config.path())
        .unwrap()
        .declined
        .expect("a stays");
    assert_eq!(kept.pool, "a");
}

#[test]
fn a_pool_of_the_same_name_made_elsewhere_clears_nothing() {
    let config = config();
    keep(
        config.path(),
        "a",
        "ssh://sam@lab",
        &Refused::Other("no room".to_owned()),
    )
    .unwrap();
    forget(config.path(), "a", "cluster:prod").unwrap();
    assert!(read_choices(config.path()).unwrap().declined.is_some());
    forget(config.path(), "a", "ssh://sam@lab").unwrap();
    assert!(read_choices(config.path()).unwrap().declined.is_none());
}

#[test]
fn a_refusal_kept_by_an_older_build_has_no_place_and_only_forget_kept_clears_it() {
    let config = config();
    let mut choices = read_choices(config.path()).unwrap();
    choices.declined = Some(serde_json::from_str(r#"{"pool":"a","reason":"no"}"#).unwrap());
    write_choices(config.path(), choices).unwrap();
    forget(config.path(), "a", "ssh://sam@lab").unwrap();
    assert!(read_choices(config.path()).unwrap().declined.is_some());
    forget_kept(config.path()).unwrap();
    assert!(read_choices(config.path()).unwrap().declined.is_none());
}

#[test]
fn a_route_spelled_with_its_socket_is_the_same_machine() {
    let config = config();
    keep(
        config.path(),
        "lab",
        "ssh://me@lab",
        &Refused::Other("no".to_owned()),
    )
    .unwrap();
    forget(config.path(), "lab", "ssh://me@lab/var/run/docker.sock").unwrap();
    assert!(read_choices(config.path()).unwrap().declined.is_none());
}

#[test]
fn a_refusal_shows_only_where_it_was_refused() {
    let config = config();
    keep(
        config.path(),
        "lab",
        "ssh://old",
        &Refused::Other("no".to_owned()),
    )
    .unwrap();
    let kept = read_choices(config.path()).unwrap().declined;
    assert!(status_of(kept.as_ref(), "ssh://old/var/run/docker.sock").is_some());
    assert!(status_of(kept.as_ref(), "ssh://new").is_none());
    assert!(status_of(kept.as_ref(), "cluster:prod").is_none());
}

#[test]
fn what_was_typed_for_a_machine_is_kept_only_where_it_is_an_address() {
    for typed in [
        "ssh://sam:hunter2@box",
        "ssh://sam:hun/hunter2@box",
        "ssh://sam:hun@hunter2@box",
        "ssh://sam:hunter2",
        "tcp://sam:hunter2@box:2376",
        "sam:hunter2@box",
        "https://sam:hunter2@box/x",
        "ssh://hunter2 @box",
    ] {
        let config = config();
        let why = crate::sshroute::Route::parse(typed)
            .err()
            .unwrap_or_else(|| format!("{typed} is refused"));
        keep(config.path(), "lab", typed, &Refused::Other(why)).unwrap();
        let kept = read_choices(config.path()).unwrap().declined.expect("kept");
        assert_eq!((kept.pool.as_str(), kept.on.as_str()), ("lab", "?"));
        assert!(!format!("{kept:?}").contains("hun"), "{typed}: {kept:?}");
        let drafts = crate::machine::dir(config.path()).join("pool-drafts");
        for file in std::fs::read_dir(drafts).unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            assert!(!text.contains("hun"), "{typed}: {text}");
        }
        forget(config.path(), "lab", "").unwrap();
        assert!(
            read_choices(config.path()).unwrap().declined.is_some(),
            "a pool made here is another"
        );
    }
}
