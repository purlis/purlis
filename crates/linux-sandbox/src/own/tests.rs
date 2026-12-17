// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

use super::{KEPT_FOR, OwnAddresses};

const fn nth(n: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(192, 0, 2, n))
}

#[test]
fn the_list_is_read_once_for_connects_close_together_and_again_later() {
    let reads = Arc::new(AtomicU8::new(0));
    let own = OwnAddresses::read_by(Box::new({
        let reads = Arc::clone(&reads);
        move || Some(vec![nth(reads.fetch_add(1, Ordering::SeqCst))])
    }));
    let start = Instant::now();
    for _ in 0..5 {
        assert_eq!(own.at(start).as_deref(), Some(&[nth(0)][..]));
    }
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(own.at(start + KEPT_FOR).as_deref(), Some(&[nth(1)][..]));
    assert_eq!(reads.load(Ordering::SeqCst), 2);
}

#[test]
fn a_list_not_read_or_empty_is_none_and_is_asked_for_again() {
    let reads = Arc::new(AtomicU8::new(0));
    let own = OwnAddresses::read_by(Box::new(move || {
        match reads.fetch_add(1, Ordering::SeqCst) {
            0 => None,
            1 => Some(Vec::new()),
            n => Some(vec![nth(n)]),
        }
    }));
    let now = Instant::now();
    assert!(own.at(now).is_none());
    assert!(own.at(now).is_none());
    assert_eq!(own.at(now).as_deref(), Some(&[nth(2)][..]));
}
