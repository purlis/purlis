// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn phone(device: &str, name: &str) -> PairedPhone {
    PairedPhone {
        device: device.into(),
        name: name.into(),
        paired_at: 100,
        last_seen: None,
        linked: false,
        approves: None,
        waiting_key: None,
    }
}

#[test]
fn inside_a_chat_phones_are_refused_before_any_host_is_looked_for() {
    for mark in [
        purlis_core::hookwire::CHAT_ENV,
        purlis_core::hookwire::SOCKET_ENV,
        purlis_core::hookwire::SANDBOXED_ENV,
        purlis_core::active::SESSION_ID_ENV,
    ] {
        let env = |name: &str| (name == mark).then(|| "1".to_owned());
        for command in [
            PhoneCommand::List,
            PhoneCommand::Remove {
                phone: "Ana’s phone".into(),
            },
        ] {
            assert_eq!(ran(&env, &command), Err(IN_A_CHAT.to_owned()), "{mark}");
        }
    }
}

#[test]
fn a_phone_is_named_by_its_id_or_by_a_name_only_it_has() {
    let phones = [
        phone("01A", "Ana’s phone"),
        phone("01B", "Work"),
        phone("01C", "Work"),
    ];

    assert_eq!(named(&phones, "01C").unwrap().device, "01C");
    assert_eq!(named(&phones, "Ana’s phone").unwrap().device, "01A");
    assert!(
        named(&phones, "Work")
            .unwrap_err()
            .contains("more than one")
    );
    assert!(
        named(&phones, "Home")
            .unwrap_err()
            .contains("no paired phone")
    );
}

#[test]
fn a_listed_phone_says_when_it_was_last_connected() {
    let mut one = phone("01A", "Ana’s\u{1b} phone");
    assert_eq!(line(&one, 500), "Ana’s phone  01A  never connected");
    one.last_seen = Some(440);
    assert_eq!(
        line(&one, 500),
        "Ana’s phone  01A  last connected 60 seconds ago"
    );
    one.linked = true;
    assert_eq!(line(&one, 500), "Ana’s phone  01A  connected now");
}
