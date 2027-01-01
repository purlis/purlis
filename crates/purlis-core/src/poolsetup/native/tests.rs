// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::runners::sshhost::tests::{a_desktop, a_host_key, a_pool, a_runner};

fn route() -> Route {
    Route::parse("ssh://ada@build-box").unwrap()
}

#[test]
fn a_key_no_one_confirmed_is_shown_and_never_trusted() {
    let key = a_host_key();
    let why = confirmed(&route(), &key, None).unwrap_err().to_string();
    assert!(why.contains(&key.fingerprint()), "{why}");
    assert!(why.contains("build-box"), "{why}");
}

#[test]
fn a_machine_that_did_not_take_its_host_back_is_said_with_what_removes_it() {
    let why = Refused::Other("no answer".to_owned());
    let said = left_there(
        &a_pool("box"),
        &a_runner("box"),
        Err(why),
        Err("no link".to_owned()),
    )
    .unwrap();
    assert!(said.contains("build-box"), "{said}");
    assert!(
        said.ends_with("/server/1.2.3/purlis serve --remove"),
        "{said}"
    );
}

#[test]
fn a_machine_that_was_not_unpaired_is_said_and_one_that_let_go_of_everything_is_not() {
    let (pool, kept) = (a_pool("box"), a_runner("box"));
    let said = left_there(&pool, &kept, Ok(()), Err("no link".to_owned())).unwrap();
    assert!(
        said.contains("paired") && said.contains("no link"),
        "{said}"
    );
    assert_eq!(left_there(&pool, &kept, Ok(()), Ok(())), None);
}

/// The machine's own copy is the one thing purlis cannot take back from here, so the person is
/// told where to end the token (#10267).
#[test]
fn a_machine_that_did_not_say_it_forgot_its_tokens_is_said_to_maybe_hold_one() {
    let why = Refused::Other("no answer".to_owned());

    let said = token_left(&a_pool("box"), &why, None);
    assert!(said.contains("build-box"), "{said}");
    assert!(said.contains("may still be there: no answer"), "{said}");
    assert!(said.ends_with("Revoke the token on the forge."), "{said}");

    let both = token_left(&a_pool("box"), &why, Some("Its service stays.".to_owned()));
    assert_eq!(both, format!("Its service stays. {said}"));
}

#[test]
fn a_name_that_is_taken_is_refused_before_any_machine_is_met() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let desktop = a_desktop();
    sshhost::keep_host_locked(
        config.path(),
        &a_pool("box"),
        &a_runner("box"),
        &desktop,
        &crate::runners::lock(config.path()),
    )
    .unwrap();
    let asked = Native {
        name: "box".into(),
        on: "ssh://nowhere.invalid".into(),
        ..Native::default()
    };
    let nothing: FindAsset = Arc::new(|_| Err("not asked".to_owned()));
    let why = create(config.path(), &asked, &desktop, nothing)
        .unwrap_err()
        .to_string();
    assert!(why.contains("on this machine already"), "{why}");
}

#[test]
fn only_the_fingerprint_the_machine_shows_confirms_it() {
    let key = a_host_key();
    let shown = format!(" {} ", key.fingerprint());
    assert!(confirmed(&route(), &key, Some(&shown)).is_ok());
    let why = confirmed(&route(), &key, Some("SHA256:another"))
        .unwrap_err()
        .to_string();
    assert!(why.contains("SHA256:another"), "{why}");
}

/// Connect, the press that shows the key, says a name's trouble before it meets the machine: the
/// name is typed on that form, and the key's page has no field to mend it in.
#[test]
fn connect_refuses_a_name_that_is_taken_or_no_pools_before_any_machine_is_met() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    sshhost::keep_host_locked(
        config.path(),
        &a_pool("box"),
        &a_runner("box"),
        &a_desktop(),
        &crate::runners::lock(config.path()),
    )
    .unwrap();
    let refused = |name: &str| {
        key_shown(config.path(), name, "ssh://nowhere.invalid")
            .unwrap_err()
            .to_string()
    };
    let taken = refused("box");
    assert!(taken.contains("named box is on this machine"), "{taken}");
    let malformed = refused("Not A Name");
    assert!(!malformed.contains("nowhere.invalid"), "{malformed}");
    assert!(malformed.contains("name"), "{malformed}");
}
