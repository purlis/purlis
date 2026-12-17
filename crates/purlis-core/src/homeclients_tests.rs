// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a home keeps of its clients (#9757): away worked out from every client, and Quiet each
//! client's own. Driven through [`Clients`] alone, on the home's clock as numbers.

use super::*;

fn phone() -> Client {
    Client::Device("phone".to_owned())
}

fn tablet() -> Client {
    Client::Device("tablet".to_owned())
}

#[test]
fn a_home_no_client_has_spoken_to_counts_the_person_away_since_it_cannot_say_when() {
    let clients = Clients::new();
    assert!(clients.away(100));
    assert_eq!(clients.away_since(100), None);
}

#[test]
fn the_person_at_the_phone_is_not_away_though_the_window_has_lost_the_keyboard() {
    let mut clients = Clients::new();
    clients.attends(&Client::Window, 10);
    clients.attends(&phone(), 20);
    clients.leaves(&Client::Window, 30);
    assert!(!clients.away(40));
    assert_eq!(clients.away_since(40), None);
}

#[test]
fn the_person_is_away_only_once_they_have_left_every_client_and_since_the_last_they_left() {
    let mut clients = Clients::new();
    clients.attends(&Client::Window, 10);
    clients.attends(&phone(), 20);
    clients.leaves(&phone(), 30);
    assert!(!clients.away(35));
    clients.leaves(&Client::Window, 40);
    assert!(clients.away(45));
    assert_eq!(clients.away_since(45), Some(40));
}

#[test]
fn the_windows_word_holds_until_it_says_otherwise() {
    let mut clients = Clients::new();
    clients.attends(&Client::Window, 10);
    assert!(!clients.away(10 + 10 * DEVICE_ATTENDS_FOR_SECS));
}

#[test]
fn a_devices_word_lapses_unless_said_again_and_the_person_is_away_from_when_it_lapsed() {
    let mut clients = Clients::new();
    clients.attends(&phone(), 100);
    let lapses = 100 + DEVICE_ATTENDS_FOR_SECS;
    assert!(!clients.away(lapses - 1));
    assert!(clients.away(lapses));
    assert_eq!(clients.away_since(lapses + 500), Some(lapses));
}

#[test]
fn a_device_that_says_it_again_stays_here_past_its_first_words_lapse() {
    let mut clients = Clients::new();
    clients.attends(&phone(), 100);
    clients.attends(&phone(), 100 + DEVICE_ATTENDS_FOR_SECS - 1);
    assert!(!clients.away(100 + DEVICE_ATTENDS_FOR_SECS + 10));
}

#[test]
fn a_device_that_says_it_left_after_its_word_lapsed_left_when_it_lapsed() {
    let mut clients = Clients::new();
    clients.attends(&phone(), 100);
    let lapses = 100 + DEVICE_ATTENDS_FOR_SECS;
    clients.leaves(&phone(), lapses + 1000);
    assert_eq!(clients.away_since(lapses + 1000), Some(lapses));
}

#[test]
fn a_connection_that_ends_takes_the_person_away_from_it_and_keeps_its_quiet() {
    let mut clients = Clients::new();
    clients.attends(&phone(), 10);
    clients.set_quiet(&phone(), true);
    clients.connection_ended(&phone(), 20);
    assert!(clients.away(21));
    assert_eq!(clients.away_since(21), Some(20));
    assert!(clients.is_quiet(&phone()));
}

#[test]
fn quiet_set_on_one_client_quiets_that_client_alone() {
    let mut clients = Clients::new();
    clients.set_quiet(&phone(), true);
    assert!(clients.is_quiet(&phone()));
    assert!(!clients.is_quiet(&tablet()));
    assert!(!clients.is_quiet(&Client::Window));
    clients.set_quiet(&phone(), false);
    assert!(!clients.is_quiet(&phone()));
}

#[test]
fn quiet_does_not_make_the_person_away() {
    let mut clients = Clients::new();
    clients.attends(&phone(), 10);
    clients.set_quiet(&phone(), true);
    assert!(!clients.away(20));
}

#[test]
fn a_removed_device_is_forgotten_with_its_quiet_and_no_longer_keeps_the_person_here() {
    let mut clients = Clients::new();
    clients.attends(&phone(), 10);
    clients.set_quiet(&phone(), true);
    clients.removed(&phone());
    assert!(clients.away(11));
    assert!(!clients.is_quiet(&phone()));
    assert_eq!(clients, Clients::new());
}

#[test]
fn a_client_that_leaves_without_having_come_changes_nothing() {
    let mut clients = Clients::new();
    clients.leaves(&tablet(), 10);
    clients.connection_ended(&phone(), 10);
    assert_eq!(clients, Clients::new());
    assert_eq!(clients.away_since(20), None);
}
