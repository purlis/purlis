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

    over("ended-once", "spare");
    assert_eq!(named("ended-once", None), ["work"]);
    over("ended-once", "work");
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

/// Another runner holds the pool's sign-ins by then, so what a chat on the old one is refused, or
/// is not, says nothing of them.
#[test]
fn only_a_runner_kept_draining_is_told_apart() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    runners::record_pool(
        config,
        &Pool::new("first", image('a'), Set::default()).unwrap(),
    )
    .unwrap();
    let (_, ours) = kept_as("desktop", 'f');
    let (old, old_answered) = kept_as("first", 'a');
    let (new, new_answered) = kept_as("first-fedcba98", 'b');
    {
        let locked = runners::lock(config);
        runners::keep_for_its_pool(config, "first", &old, &old_answered, &ours, &locked).unwrap();
        runners::succeed_locked(config, "first", &new, &new_answered, &ours, &locked).unwrap();
    }
    let kept = runners::read(config).unwrap();
    let reached = |draining: bool| {
        kept.iter()
            .find(|one| one.draining == draining)
            .map(runners::Kept::reached)
            .unwrap()
    };
    assert!(drains(config, Some(&reached(true))));
    assert!(!drains(config, Some(&reached(false))));
    assert!(!drains(config, None), "a host before 1.48 does not say");
}
