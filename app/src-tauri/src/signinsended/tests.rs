// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0
//! What ends a profile's sign-in on a pool, as far as the window says (#10438). Each test names a
//! pool of its own: what is held is the whole program's.

use purlis_core::dockerpool::{ContainerId, Image, Made, Runner, User};
use purlis_core::runners::{self, Pool, Set};
use purlis_session_protocol::hostlink::{LinkKey, Pinned};

use super::*;

fn image(digit: char) -> Image {
    Image::pinned(&format!(
        "localhost/runner@sha256:{}",
        digit.to_string().repeat(64)
    ))
    .unwrap()
}

fn kept_as(name: &str, digit: char) -> (Made, Pinned) {
    let made = Made {
        container: ContainerId::new(&digit.to_string().repeat(64)).unwrap(),
        runner: Runner::new(
            name,
            image(digit),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    };
    let pinned = Pinned {
        device: format!("01JB0RUNNER000000000000000{digit}"),
        key: LinkKey::generate().unwrap().public(),
    };
    (made, pinned)
}

/// The profiles named on pool `pool`, which keeps `profiles` (`None`: names none).
fn named(pool: &str, profiles: Option<&[&str]>) -> Vec<String> {
    let chosen: Option<Vec<String>> =
        profiles.map(|names| names.iter().map(|&n| n.to_owned()).collect());
    on([(pool, chosen.as_deref())])
        .remove(pool)
        .unwrap_or_default()
}

#[test]
fn a_refused_sign_in_is_named_once_until_it_is_over() {
    for _chat in 0..3 {
        refused_on("ended-once", "work");
    }
    refused_on("ended-once", "spare");
    assert_eq!(named("ended-once", None), ["spare", "work"]);
    assert_eq!(named("ended-other", None), Vec::<String>::new());

    signed_in("ended-once", "spare");
    assert_eq!(named("ended-once", None), ["work"]);
    signed_in("ended-once", "work");
    assert_eq!(named("ended-once", None), Vec::<String>::new());
}

#[test]
fn a_profile_taken_off_its_pool_or_a_pool_removed_is_not_named() {
    refused_on("ended-chosen", "work");
    assert_eq!(named("ended-chosen", Some(&["work"])), ["work"]);
    assert_eq!(
        named("ended-chosen", Some(&["spare"])),
        Vec::<String>::new()
    );
    assert!(!on([]).contains_key("ended-chosen"));
}

/// Pool `pool`, kept under `config`, with a new runner and its older one draining: what a link to
/// the older one reaches, and to the new one.
pub(crate) fn a_pool_moving_on(config: &Path, pool: &str) -> (String, String) {
    runners::record_pool(
        config,
        &Pool::new(pool, image('a'), Set::default()).unwrap(),
    )
    .unwrap();
    let (_, ours) = kept_as("desktop", 'f');
    let (old, old_answered) = kept_as(pool, 'a');
    let (new, new_answered) = kept_as(&format!("{pool}-fedcba98"), 'b');
    {
        let locked = runners::lock(config);
        runners::keep_for_its_pool(config, pool, &old, &old_answered, &ours, &locked).unwrap();
        runners::succeed_locked(config, pool, &new, &new_answered, &ours, &locked).unwrap();
    }
    let kept = runners::read(config).unwrap();
    let reached = |draining: bool| {
        kept.iter()
            .find(|one| one.draining == draining)
            .map(runners::Kept::reached)
            .unwrap()
    };
    (reached(true), reached(false))
}

/// Another runner holds the pool's sign-ins by then, so what a chat on the old one is refused, or
/// is not, says nothing of them.
#[test]
fn only_a_runner_kept_draining_is_told_apart() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let (old, new) = a_pool_moving_on(config, "first");
    assert!(drains(config, Some(&old)));
    assert!(!drains(config, Some(&new)));
    assert!(!drains(config, None), "a host before 1.48 does not say");
}

/// #10687: a restart would end the chat's run, so a chat whose runner is not known stays where it
/// is while its pool has an older runner, and where the pools could not be read.
#[test]
fn a_chat_whose_runner_is_not_known_may_be_on_the_one_its_pool_drains() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    assert!(!may_drain(config, "first", None), "no pool drains one");
    let (old, new) = a_pool_moving_on(config, "first");
    assert!(may_drain(config, "first", Some(&old)));
    assert!(!may_drain(config, "first", Some(&new)));
    assert!(may_drain(config, "first", None));
    assert!(!may_drain(config, "second", None), "another pool's");
    std::fs::write(purlis_core::machine::dir(config).join("runners.json"), "[").unwrap();
    assert!(
        may_drain(config, "first", Some(&new)),
        "it could not be read"
    );
}

/// **A sign-out is no sign-in that ended** (#10438): the turns its open chats are refused after it
/// name nothing, until the profile is signed in again or a turn that began since shows that it is.
#[test]
fn a_profile_the_person_signed_out_is_not_named_until_it_is_signed_in_again() {
    let pool = "ended-signed-out";
    refused_on(pool, "work");
    signed_out(pool, "work");
    assert_eq!(named(pool, None), Vec::<String>::new());
    refused_on(pool, "work");
    assert_eq!(named(pool, None), Vec::<String>::new());

    // A turn under way at the sign-out ends as it would have.
    works_on(pool, "work", Some("one"));
    refused_on(pool, "work");
    assert_eq!(named(pool, None), Vec::<String>::new());

    turn_began(pool, "work", Some("two"));
    works_on(pool, "work", Some("one"));
    refused_on(pool, "work");
    assert_eq!(named(pool, None), Vec::<String>::new());
    works_on(pool, "work", Some("two"));
    refused_on(pool, "work");
    assert_eq!(named(pool, None), ["work"], "signed in again elsewhere");

    signed_out(pool, "work");
    signed_in(pool, "work");
    refused_on(pool, "work");
    assert_eq!(named(pool, None), ["work"]);
}

/// #10688: a sign-in made while the pool was asked is newer than what it answered, so the refusal
/// from before it names nothing.
#[test]
fn a_refusal_a_sign_in_came_after_is_not_named() {
    let pool = "ended-overtaken";
    let refusal = Refusal::of(pool.to_owned(), "work".to_owned());
    signed_in(pool, "work");
    refusal.name();
    assert_eq!(named(pool, None), Vec::<String>::new());

    Refusal::of(pool.to_owned(), "work".to_owned()).name();
    assert_eq!(named(pool, None), ["work"], "one after it is");
}

/// An older version kept on a native SSH host drains as a Docker pool's older runner does.
#[test]
fn a_native_host_s_older_version_is_told_apart_too() {
    use purlis_core::runners::{HostKept, HostPool, sshhost};
    use purlis_core::sshroute::{HostKey, Route};
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let pinned = |device: &str| Pinned {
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
        pinned: pinned("01JB0RUNNER0000000000000000"),
        paired: 1_800_000_000,
        landlock: None,
    };
    let new = HostKept {
        version: "1.2.4".into(),
        binary: "/home/ada/.config/purlis/server/1.2.4/purlis".into(),
        ..old.clone()
    };
    let ours = pinned("01JA0DESKT0P00000000000000");
    let locked = runners::lock(config);
    sshhost::keep_host_locked(config, &pool, &old, &ours, &locked).unwrap();
    sshhost::move_host_locked(config, &old, &new, &locked).unwrap();
    assert!(drains(config, Some(&old.reached())));
    assert!(!drains(config, Some(&new.reached())));
    assert!(may_drain(config, "box", Some(&old.reached())));
    assert!(!may_drain(config, "box", Some(&new.reached())));
    assert!(may_drain(config, "box", None));
}
