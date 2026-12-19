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

/// A home with the phone and the tablet registered, as their keys are pinned.
fn home() -> Clients {
    let mut clients = Clients::new();
    clients.register("phone").expect("room for the phone");
    clients.register("tablet").expect("room for the tablet");
    clients
}

#[test]
fn a_home_no_client_has_spoken_to_counts_the_person_away_since_it_cannot_say_when() {
    let clients = Clients::new();
    assert!(clients.away(100));
    assert_eq!(clients.away_since(100), None);
}

#[test]
fn the_person_at_the_phone_is_not_away_though_the_window_has_lost_the_keyboard() {
    let mut clients = home();
    clients.attends(&Client::Window, 10);
    clients.attends(&phone(), 20);
    clients.leaves(&Client::Window, 30);
    assert!(!clients.away(40));
    assert_eq!(clients.away_since(40), None);
}

#[test]
fn the_person_is_away_only_once_they_have_left_every_client_and_since_the_last_they_left() {
    let mut clients = home();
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
    let mut clients = home();
    clients.attends(&Client::Window, 10);
    assert!(!clients.away(10 + 10 * DEVICE_ATTENDS_FOR_SECS));
}

#[test]
fn a_devices_word_lapses_unless_said_again_and_the_person_is_away_from_when_it_lapsed() {
    let mut clients = home();
    clients.attends(&phone(), 100);
    let lapses = 100 + DEVICE_ATTENDS_FOR_SECS;
    assert!(!clients.away(lapses - 1));
    assert!(clients.away(lapses));
    assert_eq!(clients.away_since(lapses + 500), Some(lapses));
}

#[test]
fn a_device_that_says_it_again_stays_here_past_its_first_words_lapse() {
    let mut clients = home();
    clients.attends(&phone(), 100);
    clients.attends(&phone(), 100 + DEVICE_ATTENDS_FOR_SECS - 1);
    assert!(!clients.away(100 + DEVICE_ATTENDS_FOR_SECS + 10));
}

#[test]
fn a_device_that_says_it_left_after_its_word_lapsed_left_when_it_lapsed() {
    let mut clients = home();
    clients.attends(&phone(), 100);
    let lapses = 100 + DEVICE_ATTENDS_FOR_SECS;
    clients.leaves(&phone(), lapses + 1000);
    assert_eq!(clients.away_since(lapses + 1000), Some(lapses));
}

#[test]
fn a_connection_that_ends_takes_the_person_away_from_it_and_keeps_its_quiet() {
    let mut clients = home();
    clients.attends(&phone(), 10);
    clients.set_quiet(&phone(), true);
    clients.connection_ended(&phone(), 20);
    assert!(clients.away(21));
    assert_eq!(clients.away_since(21), Some(20));
    assert!(clients.is_quiet(&phone()));
}

#[test]
fn quiet_set_on_one_client_quiets_that_client_alone() {
    let mut clients = home();
    clients.set_quiet(&phone(), true);
    assert!(clients.is_quiet(&phone()));
    assert!(!clients.is_quiet(&tablet()));
    assert!(!clients.is_quiet(&Client::Window));
    clients.set_quiet(&phone(), false);
    assert!(!clients.is_quiet(&phone()));
}

#[test]
fn quiet_does_not_make_the_person_away() {
    let mut clients = home();
    clients.attends(&phone(), 10);
    clients.set_quiet(&phone(), true);
    assert!(!clients.away(20));
}

#[test]
fn a_removed_device_is_forgotten_with_its_quiet_and_no_longer_keeps_the_person_here() {
    let mut clients = Clients::new();
    clients.register("phone").expect("room for the phone");
    clients.attends(&phone(), 10);
    clients.set_quiet(&phone(), true);
    clients.removed(&phone());
    assert!(clients.away(11));
    assert!(!clients.is_quiet(&phone()));
    assert_eq!(clients, Clients::new());
}

#[test]
fn a_client_that_leaves_without_having_come_changes_nothing() {
    let mut clients = home();
    clients.leaves(&tablet(), 10);
    clients.connection_ended(&phone(), 10);
    assert_eq!(clients, home());
    assert_eq!(clients.away_since(20), None);
}

#[test]
fn the_person_is_away_exactly_when_a_devices_word_lapses_and_not_a_second_before() {
    let mut clients = home();
    clients.attends(&phone(), 100);
    let lapses = 100 + DEVICE_ATTENDS_FOR_SECS;
    assert!(!clients.away(lapses - 1));
    assert_eq!(clients.away_since(lapses - 1), None);
    assert!(clients.away(lapses));
    assert_eq!(clients.away_since(lapses), Some(lapses));
}

#[test]
fn a_device_that_left_came_back_and_lapsed_counts_the_person_away_from_the_later_lapse() {
    let mut clients = home();
    clients.attends(&phone(), 100);
    clients.leaves(&phone(), 120);
    assert_eq!(clients.away_since(150), Some(120));
    clients.attends(&phone(), 200);
    assert!(!clients.away(250));
    let lapses = 200 + DEVICE_ATTENDS_FOR_SECS;
    assert_eq!(clients.away_since(lapses + 10), Some(lapses));
}

#[test]
fn a_renewal_with_an_earlier_time_does_not_shorten_a_devices_word() {
    let mut clients = home();
    clients.attends(&phone(), 100);
    clients.attends(&phone(), 50);
    assert!(!clients.away(100 + DEVICE_ATTENDS_FOR_SECS - 1));
}

#[test]
fn away_since_never_lies_after_the_time_it_is_asked_at() {
    let mut clients = home();
    clients.attends(&Client::Window, 100);
    clients.leaves(&Client::Window, 200);
    assert_eq!(clients.away_since(150), Some(150));
    assert_eq!(clients.away_since(300), Some(200));
}

#[test]
fn a_window_whose_connection_ended_leaves_the_person_away() {
    let mut clients = home();
    clients.attends(&Client::Window, 10);
    clients.connection_ended(&Client::Window, 20);
    assert!(clients.away(21));
    assert_eq!(clients.away_since(21), Some(20));
}

#[test]
fn a_device_never_registered_is_not_heard() {
    let mut clients = home();
    let stranger = Client::Device("stranger".to_owned());
    clients.attends(&stranger, 10);
    clients.set_quiet(&stranger, true);
    assert!(clients.away(11));
    assert!(!clients.is_quiet(&stranger));
    assert_eq!(clients, home());
}

#[test]
fn a_word_from_a_removed_device_that_arrives_late_leaves_the_person_away() {
    let mut clients = home();
    clients.attends(&phone(), 10);
    clients.removed(&phone());
    clients.attends(&phone(), 11);
    clients.set_quiet(&phone(), true);
    assert!(clients.away(12));
    assert!(!clients.is_quiet(&phone()));
}

#[test]
fn a_device_past_the_most_a_home_registers_is_refused_and_not_heard() {
    let mut clients = Clients::new();
    for n in 0..MOST_DEVICES {
        clients
            .register(&format!("device-{n}"))
            .expect("room for this device");
    }
    clients
        .register("device-0")
        .expect("one registered already is no change");
    assert_eq!(clients.register("one-more"), Err(TooManyDevices));

    let one_more = Client::Device("one-more".to_owned());
    clients.attends(&one_more, 10);
    assert!(clients.away(11));
}

#[test]
fn a_client_that_is_no_longer_quiet_and_says_nothing_is_let_go() {
    let mut clients = home();
    clients.attends(&phone(), 10);
    clients.set_quiet(&phone(), true);
    clients.leaves(&phone(), 20);
    assert_eq!(clients.kept.len(), 1, "its Quiet is kept");
    clients.set_quiet(&phone(), false);
    assert!(clients.kept.is_empty());
}

/// Seen and snoozed are the home's records, keyed by what was seen or snoozed and never by the
/// client: two clients reach the same records through the home's data home, so a mark one made
/// reads the same on the other.
#[test]
fn an_ask_seen_or_snoozed_on_one_client_reads_the_same_on_another() {
    use crate::inboxupdates::Store;

    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).expect("a project");
    let on_the_window = Store::in_data(&dir.path().join("data"));
    let on_the_phone = Store::in_data(&dir.path().join("data"));

    on_the_phone
        .see(&root, &["ask:a1".to_owned()], 100)
        .expect("seen");
    let held = [(7_u32, vec!["ask:a2".to_owned()])].into_iter().collect();
    on_the_phone
        .snooze(&root, held, Some(500))
        .expect("snoozed");

    assert!(on_the_window.seen(&root).contains_key("ask:a1"));
    assert!(on_the_window.snoozed(&root).contains_key(&7));
}
