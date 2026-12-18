// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use super::{KEPT_FOR, OwnAddresses, RefusedOn};
use crate::profile::{Op, Profile, Remote};

/// A connect's own moment after `start`, one later than the last for each `n`.
fn after(start: Instant, n: u64) -> Instant {
    start + Duration::from_millis(n)
}

const fn nth(n: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(192, 0, 2, n))
}

fn at(ip: &str) -> IpAddr {
    ip.parse().expect("an address")
}

/// Addresses read by `lists`, given how many times they were read before, and that count.
fn read_as(
    lists: impl Fn(u8) -> Option<Vec<IpAddr>> + Send + Sync + 'static,
) -> (OwnAddresses, Arc<AtomicU8>) {
    let reads = Arc::new(AtomicU8::new(0));
    let own = OwnAddresses::read_by(Box::new({
        let reads = Arc::clone(&reads);
        move || lists(reads.fetch_add(1, Ordering::SeqCst))
    }));
    (own, reads)
}

/// The floor's answer for an address of this machine on no given port, or another machine's.
fn floor(here: bool) -> bool {
    !here
}

#[test]
fn connects_to_an_address_in_the_list_read_it_once_in_a_while() {
    let (own, reads) = read_as(|_| Some(vec![nth(1)]));
    let start = Instant::now();
    for n in 0..5 {
        assert!(!own.judge(nth(1), after(start, n), floor).allowed);
    }
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert!(!own.judge(nth(1), start + KEPT_FOR, floor).allowed);
    assert_eq!(reads.load(Ordering::SeqCst), 2);
}

#[test]
fn an_address_gained_since_the_list_was_read_is_this_machine_s_at_the_next_connect() {
    let (own, reads) = read_as(|n| {
        Some(if n == 0 {
            vec![nth(1)]
        } else {
            vec![nth(1), nth(2)]
        })
    });
    let start = Instant::now();
    assert!(!own.judge(nth(1), start, floor).allowed);
    let gained = own.judge(nth(2), after(start, 1), floor);
    assert!(!gained.allowed);
    assert_eq!(gained.refused_on(), RefusedOn::OwnAddress);
    assert_eq!(reads.load(Ordering::SeqCst), 2);
}

#[test]
fn an_address_not_in_the_list_is_judged_by_one_read_for_its_own_connect() {
    let (own, reads) = read_as(|_| Some(vec![nth(1)]));
    let start = Instant::now();
    for n in 0..3 {
        assert!(own.judge(nth(9), after(start, n), floor).allowed);
    }
    assert_eq!(reads.load(Ordering::SeqCst), 3);
    // Read already for a connect no earlier than this one.
    assert!(own.judge(nth(9), after(start, 2), floor).allowed);
    assert_eq!(reads.load(Ordering::SeqCst), 3);
}

#[test]
fn a_list_not_read_or_empty_judges_no_address_and_is_asked_for_again() {
    let (own, _) = read_as(|n| match n {
        0 => None,
        1 => Some(Vec::new()),
        _ => Some(vec![nth(1)]),
    });
    let start = Instant::now();
    for n in 0..2 {
        let judged = own.judge(nth(9), after(start, n), floor);
        assert!(!judged.allowed);
        assert_eq!(judged.refused_on(), RefusedOn::Unread);
    }
    assert!(own.judge(nth(9), after(start, 2), floor).allowed);
}

#[test]
fn a_refusal_is_told_by_the_list_it_was_judged_by() {
    // Read again after the refusal, the list would say another machine's.
    let (own, reads) = read_as(|n| (n > 0).then(|| vec![nth(1)]));
    let judged = own.judge(nth(9), Instant::now(), floor);
    assert!(!judged.allowed);
    assert_eq!(judged.refused_on(), RefusedOn::Unread);
    assert_eq!(judged.refused_on(), RefusedOn::Unread);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}

#[test]
fn the_list_is_read_only_where_the_profile_s_answer_turns_on_it() {
    let (own, reads) = read_as(|_| None);
    let now = Instant::now();
    assert!(own.judge(nth(9), now, |_| true).allowed);
    let refused = own.judge(nth(9), now, |_| false);
    assert!(!refused.allowed);
    assert_eq!(reads.load(Ordering::SeqCst), 0);
    // Refused whatever machine it is on, so not for want of the list.
    assert_eq!(refused.refused_on(), RefusedOn::Elsewhere);
}

#[test]
fn a_refusal_names_a_service_here_only_at_the_addresses_a_grant_does() {
    let (own, _) = read_as(|_| Some(vec![nth(1)]));
    let now = Instant::now();
    for (ip, on) in [
        ("127.0.0.1", RefusedOn::Service),
        ("::1", RefusedOn::Service),
        ("127.8.0.1", RefusedOn::OwnAddress),
        ("0.0.0.0", RefusedOn::OwnAddress),
        ("::ffff:127.0.0.1", RefusedOn::OwnAddress),
        ("192.0.2.1", RefusedOn::OwnAddress),
        ("::ffff:192.0.2.1", RefusedOn::OwnAddress),
        ("192.0.2.9", RefusedOn::Elsewhere),
    ] {
        assert_eq!(own.judge(at(ip), now, |_| false).refused_on(), on, "{ip}");
    }
}

/// The floor's rules as the supervisor judges a connect by them: the multicast address the
/// wrap's own test dials is another machine's only once the list was read.
#[test]
fn at_the_floor_a_multicast_address_is_dialled_only_where_the_list_was_read() {
    let profile = Profile::parse(
        "(version 1)\n(allow default)\n(deny network-outbound (remote ip \"localhost:*\"))\n",
    )
    .expect("a profile");
    let ip = at("224.0.0.1");
    let allows = |here| profile.allows(&Op::Connect(Remote::Ip { ip, port: 9, here }));
    let (unread, reads) = read_as(|_| None);
    let judged = unread.judge(ip, Instant::now(), allows);
    assert!(!judged.allowed);
    assert_eq!(judged.refused_on(), RefusedOn::Unread);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    let (listed, reads) = read_as(|_| Some(vec![nth(1)]));
    assert!(listed.judge(ip, Instant::now(), allows).allowed);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}
