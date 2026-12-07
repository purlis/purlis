// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`finished.rs` still decides** (R-221, C3.1; design §4.2, D6.4, C22): a RequestCache entry
//! only supplies a `Request`. A cached "merged" answer whose commit is not an ancestor of the
//! folder's local tip leaves the folder unfinished, however the cache came to hold it: only
//! `merged::holding`'s whole-commit check and `merge-base --is-ancestor` reach
//! `InMergedRequest`.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::finished::{CacheKey, Request, RequestCache};
use purlis_core::forge::Kind;
use purlis_core::sweep::{Freshness, Pending, Trigger};

use super::super::support::{self, git};
use super::{ahead, folders, swept_by};

fn sha(dir: &Path, rev: &str) -> String {
    String::from_utf8(git(dir, &["rev-parse", rev]).stdout)
        .unwrap()
        .trim()
        .to_owned()
}

fn merged(number: u64, head: String) -> Request {
    Request::Merged {
        number,
        head,
        head_ref: format!("refs/pull/{number}/head"),
        base: Some("main".into()),
    }
}

#[test]
fn a_cached_merged_answer_off_the_local_tip_finishes_nothing() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let stale = ahead(&f.plane, "alpha", "api", "stale");
    let control = ahead(&f.plane, "alpha", "api", "control");
    let cache = RequestCache::empty();
    cache.bind("alpha", "api", Kind::GitHub, "github.com", "acme/api");
    let key = |branch: &str| CacheKey::new(Kind::GitHub, "github.com", "acme/api", branch);
    // The base's own commit: in the clone, a whole id, and not holding `stale`'s tip.
    cache.keep(key("stale"), merged(7, sha(&f.clone, "main")));
    // The positive control: its request's head is its tip.
    cache.keep(key("control"), merged(8, sha(&control, "HEAD")));
    let _ = stale;
    let asks = AtomicUsize::new(0);
    let forge = |_: &str, _: &str, _: &str| {
        asks.fetch_add(1, Ordering::SeqCst);
        Request::None
    };
    let pending = Pending::new(
        folders(&[("alpha", "api", "stale"), ("alpha", "api", "control")]),
        Trigger::PrMergeSeen(7),
        Freshness::Fresh,
    );
    let swept = swept_by(
        &f.plane,
        pending.scope.clone(),
        pending.forges(&forge, &cache),
    );
    assert_eq!(
        asks.load(Ordering::SeqCst),
        0,
        "both answered from the cache"
    );
    let proposed: Vec<&str> = swept
        .proposed
        .iter()
        .map(|(folder, _)| folder.piece.as_str())
        .collect();
    assert_eq!(
        proposed,
        ["control"],
        "only the folder whose tip is inside its merged head is finished: {:?}",
        swept.kept
    );
    assert!(
        swept.kept.iter().any(|(folder, _)| folder.piece == "stale"),
        "{:?}",
        swept.kept
    );
}
