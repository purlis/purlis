// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A forge that asks nothing** (R-087, V2 part; D7.6, design §3.3): a `Pending` marked
//! `CacheOnly` runs with `Forges::cache_only`, which answers only from the RequestCache. Over
//! an empty cache no forge request is sent, an ahead branch is kept as `AheadUnasked`, and a
//! folder on its base is still proposed, since it needs no forge question.
//!
//! **Backed by the cache** (R-087's later part, C2): over a cache the merge watch filled with one
//! `Merged` answer, that branch is answered from it, with no forge request either, and every
//! other ahead branch is still kept as `AheadUnasked`.

use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::finished::{CacheKey, Forges, NotFinished, Request, RequestCache};
use purlis_core::forge::Kind;
use purlis_core::sweep::{Freshness, Kept, Pending, Trigger};

use super::super::support;
use super::{ahead, cut, every, swept_by};

#[test]
fn a_cache_only_sweep_sends_no_forge_request_and_keeps_an_unasked_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    for n in 0..5 {
        ahead(&f.plane, "alpha", "api", &format!("ahead-{n}"));
    }
    cut(&f.plane, "alpha", "api", "on-base");
    let asks = AtomicUsize::new(0);
    let forge = |_: &str, _: &str, _: &str| {
        asks.fetch_add(1, Ordering::SeqCst);
        Request::None
    };

    // The positive control: the same reading, asking the fake, asks it once per ahead folder.
    swept_by(&f.plane, every(&["alpha"]), Forges::asking(&forge));
    assert_eq!(
        asks.swap(0, Ordering::SeqCst),
        5,
        "the fake forge is asked when it is passed"
    );

    let cache = RequestCache::empty();
    cache.bind("alpha", "api", Kind::GitHub, "github.com", "acme/api");
    cache.keep(
        CacheKey::new(Kind::GitHub, "github.com", "acme/api", "ahead-0"),
        Request::Merged {
            number: 7,
            head: "0".repeat(40),
            head_ref: "refs/pull/7/head".into(),
            base: Some("main".into()),
        },
    );
    let pending = Pending::new(
        every(&["alpha"]),
        Trigger::ProjectOpened,
        Freshness::CacheOnly,
    );
    let swept = swept_by(
        &f.plane,
        pending.scope.clone(),
        pending.forges(&forge, &cache),
    );

    assert_eq!(
        asks.load(Ordering::SeqCst),
        0,
        "a cache-only run sends no forge request"
    );
    let mut kept: Vec<_> = swept
        .kept
        .iter()
        .map(|(folder, why)| (folder.piece.clone(), why.clone()))
        .collect();
    kept.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(kept.len(), 5, "{kept:?}");
    for (piece, why) in &kept {
        // The cache's own words for a branch it holds no answer for.
        let no_answer = matches!(
            why,
            Kept::Not(NotFinished::AheadUnasked(said)) if said.to_string().contains("no answer for the branch is kept")
        );
        if piece == "ahead-0" {
            // Its request's head is fetched from origin, which this clone lacks: what keeps it
            // is git, not a missing answer.
            assert!(!no_answer, "{piece} is answered from the cache: {why:?}");
        } else {
            assert!(no_answer, "{piece} is kept as unasked: {why:?}");
        }
    }
    let proposed: Vec<&str> = swept
        .proposed
        .iter()
        .map(|(folder, _)| folder.piece.as_str())
        .collect();
    assert_eq!(
        proposed,
        ["on-base"],
        "a folder on its base is finished without the forge"
    );
}
