// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The RequestCache** (R-222; design §4.3, D6.18, C22), on T1's `VirtualClock`: a negative
//! `by_head` answer (`Open` or `None`) reads as no answer at 24 h, or at once once a list change
//! names its branch (`forget`), whichever is first, so its folder is kept as `Unasked`; a
//! positive one (`Merged`) survives 48 h and ends only at `forget`. A fresh sweep's forge answers
//! from the cache and asks on a miss, once; a cache-only one over the same cache asks nothing.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::finished::{CacheKey, Forges, Request, RequestCache};
use purlis_core::forge::Kind;
use purlis_core::forge::budget::VirtualClock;

const HOUR: u64 = 60 * 60 * 1_000;

fn key(branch: &str) -> CacheKey {
    CacheKey::new(Kind::GitHub, "GitHub.com", "acme/api", branch)
}

fn merged() -> Request {
    Request::Merged {
        number: 7,
        head: "a".repeat(40),
        head_ref: "refs/pull/7/head".into(),
        base: Some("main".into()),
    }
}

#[test]
fn a_negative_answer_lasts_a_day_and_a_positive_one_until_the_list_names_it() {
    let clock = Arc::new(VirtualClock::new(1_800_000_000_000, 0));
    let cache = RequestCache::new(clock.clone());
    cache.keep(key("open"), open(3));
    cache.keep(key("none"), Request::None);
    cache.keep(key("named"), open(4));
    cache.keep(key("merged"), merged());
    cache.keep(key("unasked"), Request::Unasked("offline".into()));
    assert_eq!(cache.answer(&key("unasked")), None, "Unasked is no answer");

    // A list change names one negative branch: it is gone at once.
    cache.forget(&key("named"));
    assert_eq!(cache.answer(&key("named")), None);

    clock.advance(24 * HOUR - 1);
    assert_eq!(
        cache.answer(&key("open")),
        Some(open(3)),
        "a negative answer holds for just under a day"
    );
    assert_eq!(cache.answer(&key("none")), Some(Request::None));
    clock.advance(1);
    assert_eq!(cache.answer(&key("open")), None, "and not at 24 h");
    assert_eq!(cache.answer(&key("none")), None);

    clock.advance(24 * HOUR);
    assert_eq!(
        cache.answer(&key("merged")),
        Some(merged()),
        "a positive answer survives 48 h"
    );
    cache.forget(&key("merged"));
    assert_eq!(
        cache.answer(&key("merged")),
        None,
        "and ends when the list names it"
    );
}

#[test]
fn a_fresh_sweeps_forge_asks_on_a_miss_once_and_a_cache_only_one_never() {
    let clock = Arc::new(VirtualClock::new(1_800_000_000_000, 0));
    let cache = RequestCache::new(clock.clone());
    cache.bind("alpha", "api", Kind::GitHub, "github.com", "acme/api");
    let asks = AtomicUsize::new(0);
    let forge = |_: &str, _: &str, _: &str| {
        asks.fetch_add(1, Ordering::SeqCst);
        Request::None
    };

    let fresh = Forges::cached(&forge, &cache);
    assert_eq!(fresh.ask("alpha", "api", "lane"), Request::None);
    assert_eq!(fresh.ask("alpha", "api", "lane"), Request::None);
    assert_eq!(
        asks.load(Ordering::SeqCst),
        1,
        "a miss asks the forge, and the answer is kept"
    );
    assert_eq!(
        cache.answer(&key("lane")),
        Some(Request::None),
        "kept by the forge, the path and the head ref"
    );

    let only = Forges::cache_only(&cache);
    assert_eq!(only.ask("alpha", "api", "lane"), Request::None);
    assert!(
        matches!(only.ask("alpha", "api", "other"), Request::Unasked(_)),
        "an uncached branch reads Unasked"
    );
    assert!(
        matches!(only.ask("beta", "api", "lane"), Request::Unasked(_)),
        "a clone never bound has no answer"
    );
    assert_eq!(
        asks.load(Ordering::SeqCst),
        1,
        "a cache-only forge asks nothing"
    );

    clock.advance(24 * HOUR);
    assert!(
        matches!(only.ask("alpha", "api", "lane"), Request::Unasked(_)),
        "a day on, the negative answer is no answer"
    );
}

/// An open request, as `by_head` answers one.
fn open(number: u64) -> Request {
    Request::Open {
        number,
        mergeable: purlis_core::forge::pr::Mergeable::Unknown,
        checks: purlis_core::reposmodel::Checks::None,
    }
}
