// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::phones::Gave;

const HOME: &str = "01J9HME0000000000000000000";
const PHONE: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A2A";
const NUMBER: &str = "123456";

fn record() -> PhoneRecord {
    PhoneRecord {
        device: PHONE.into(),
        name: "Sam's iPhone".into(),
        link_key: "aa".into(),
        device_key: "bb".into(),
        approves: HeldKey::OldKey {
            key: "cc".into(),
            until: u64::MAX,
        },
        waiting: None,
        gave: Gave::default(),
        paired_at: 5,
        last_seen: None,
    }
}

fn phones() -> Arc<Phones> {
    Arc::new(Phones::in_memory(HOME))
}

fn paired(phones: &Phones) -> usize {
    phones.now().unwrap().phones.len()
}

/// A pairing whose phone waits for its number.
fn waiting() -> (Pairing, Spent) {
    let pairing = Pairing::default();
    let code = pairing.begins().unwrap();
    let spent = pairing.spends(&code).unwrap();
    assert!(pairing.introduced(spent.number, record(), NUMBER.into()));
    (pairing, spent)
}

#[tokio::test(start_paused = true)]
async fn a_pairing_code_is_spent_by_the_first_completed_handshake() {
    let pairing = Pairing::default();
    assert!(matches!(pairing.may_dial(), Err(NotUpgraded::NoCode)));
    let code = pairing.begins().unwrap();
    assert!(pairing.may_dial().is_ok());

    assert!(pairing.spends(&code).is_some());

    assert!(pairing.spends(&code).is_none());
    assert!(matches!(pairing.may_dial(), Err(NotUpgraded::CodeUsed)));
}

#[tokio::test(start_paused = true)]
async fn an_expired_pairing_code_is_refused() {
    let pairing = Pairing::default();
    let code = pairing.begins().unwrap();
    tokio::time::advance(LIVES_FOR).await;

    assert!(pairing.spends(&code).is_none());
    assert!(matches!(pairing.may_dial(), Err(NotUpgraded::CodeExpired)));
    assert!(!pairing.is_on());
    assert_eq!(
        pairing.now().unwrap().ended,
        Some(PairingEnded::CodeExpired)
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_dialer_is_counted_and_spends_no_code() {
    let pairing = Pairing::default();
    let code = pairing.begins().unwrap();
    pairing.failed();
    pairing.failed();

    assert_eq!(pairing.now().unwrap().tried, 2);
    assert!(pairing.spends(&code).is_some());
}

#[tokio::test(start_paused = true)]
async fn a_new_code_ends_the_old_and_its_waiting_pairing() {
    let (pairing, spent) = waiting();
    let old = pairing.begins().unwrap();
    assert_eq!(*spent.heard.borrow(), Heard::NotPaired(CANCELLED));
    let new = pairing.begins().unwrap();

    assert!(pairing.spends(&old).is_none());
    let phones = phones();
    assert!(pairing.confirmed(NUMBER, &phones).is_err());
    assert_eq!(paired(&phones), 0);
    // The phone of the ended pairing changes nothing of the new one.
    assert!(!pairing.introduced(spent.number, record(), NUMBER.into()));
    pairing.left(spent.number, PairingEnded::PhoneLeft);
    assert!(pairing.spends(&new).is_some());
}

#[tokio::test(start_paused = true)]
async fn a_pairing_not_confirmed_in_two_minutes_ends() {
    let (pairing, spent) = waiting();
    tokio::time::advance(LIVES_FOR).await;

    let phones = phones();
    assert!(pairing.confirmed(NUMBER, &phones).is_err());
    assert_eq!(paired(&phones), 0);
    assert_eq!(*spent.heard.borrow(), Heard::NotPaired(TOO_LATE));
}

#[tokio::test(start_paused = true)]
async fn a_wrong_number_typed_in_the_window_ends_the_pairing_and_writes_no_record() {
    for wrong in ["123457", "", "12345", "1234567"] {
        let (pairing, spent) = waiting();
        let phones = phones();

        assert!(pairing.confirmed(wrong, &phones).is_err());

        assert_eq!(*spent.heard.borrow(), Heard::NotPaired(WRONG_NUMBER));
        // The right one is too late now.
        assert!(pairing.confirmed(NUMBER, &phones).is_err());
        assert_eq!(paired(&phones), 0);
    }
}

#[tokio::test(start_paused = true)]
async fn the_right_number_writes_the_record_and_then_tells_the_phone() {
    let (pairing, spent) = waiting();
    let phones = phones();

    let paired_as = pairing.confirmed(NUMBER, &phones).unwrap();
    assert_eq!(paired_as.device, PHONE);
    assert_eq!(paired_as.replaced, None);

    assert_eq!(paired(&phones), 1);
    assert_eq!(*spent.heard.borrow(), Heard::Paired(PHONE.into()));
    assert!(pairing.confirmed(NUMBER, &phones).is_err());
}

#[tokio::test(start_paused = true)]
async fn a_phone_that_cannot_be_kept_is_told_it_is_not_paired() {
    let (pairing, spent) = waiting();
    let phones = phones();
    phones.add(record()).unwrap();

    assert!(pairing.confirmed(NUMBER, &phones).is_err());

    assert!(matches!(*spent.heard.borrow(), Heard::NotPaired(_)));
    assert_eq!(paired(&phones), 1);
}

#[tokio::test(start_paused = true)]
async fn no_number_is_taken_before_the_phone_has_introduced_itself() {
    let pairing = Pairing::default();
    let code = pairing.begins().unwrap();
    let phones = phones();
    assert!(pairing.confirmed(NUMBER, &phones).is_err());
    let spent = pairing.spends(&code).unwrap();

    assert!(pairing.confirmed(NUMBER, &phones).is_err());

    // Which ends nothing: the phone may still introduce itself.
    assert!(pairing.introduced(spent.number, record(), NUMBER.into()));
    assert!(pairing.confirmed(NUMBER, &phones).is_ok());
}

#[tokio::test(start_paused = true)]
async fn the_window_is_never_shown_the_code_or_the_number() {
    let (pairing, _spent) = waiting();
    let shown = serde_json::to_string(&pairing.now().unwrap()).unwrap();
    assert!(shown.contains("Sam's iPhone"), "{shown}");
    assert!(!shown.contains(NUMBER), "{shown}");
}

#[tokio::test(start_paused = true)]
async fn each_way_a_pairing_fails_is_told_once_for_the_event_log_and_a_cancelled_one_is_not() {
    let pairing = Pairing::default();
    pairing.begins().unwrap();
    pairing.failed();
    pairing.failed();
    assert_eq!(pairing.unrecorded(), [(NotPaired::CodeNotKnown, 1)]);
    tokio::time::advance(LIVES_FOR).await;
    // Told though nobody looked at it since, and though a new code follows it.
    pairing.begins().unwrap();
    assert_eq!(pairing.unrecorded(), [(NotPaired::CodeExpired, 2)]);
    pairing.cancelled();
    assert!(pairing.unrecorded().is_empty());

    let (pairing, _spent) = waiting();
    assert!(pairing.confirmed("000000", &phones()).is_err());
    assert_eq!(pairing.unrecorded(), [(NotPaired::WrongNumber, 0)]);
    let (pairing, spent) = waiting();
    pairing.left(spent.number, PairingEnded::PhoneLeft);
    assert_eq!(pairing.unrecorded(), [(NotPaired::PhoneLeft, 0)]);
}
