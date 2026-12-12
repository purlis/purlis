// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::Kind;
use crate::forge::pr::{Mergeable, Merging, Request as Pull, State};
use crate::reposmodel::Checks;

fn pull(number: u64, state: State) -> Pull {
    Pull {
        number,
        url: format!("https://github.com/o/r/pull/{number}"),
        state,
        head: "a".repeat(40),
        base: Some("main".to_owned()),
        mergeable: Mergeable::Unknown,
    }
}

/// **An open request said by its number alone** knows nothing of how it merges or of its checks
/// (M2, D28.32): what a test or a caller that only has the number builds.
#[test]
fn an_open_request_by_its_number_alone_says_nothing_of_how_it_merges() {
    assert_eq!(
        Request::open(12),
        Request::Open {
            number: 12,
            mergeable: crate::forge::pr::Mergeable::Unknown,
            checks: crate::reposmodel::Checks::None,
            head: None,
        }
    );
}

#[test]
fn an_open_request_carries_its_number_and_no_request_reads_none() {
    // Dormancy needs to tell an open request from none (design §6.1, R-269).
    assert_eq!(
        answered(Kind::GitHub, Ok(Some(pull(8005, State::Open)))),
        Request::Open {
            number: 8005,
            mergeable: Mergeable::Unknown,
            checks: Checks::None,
            // The commit `by_head` named as its head (#8855).
            head: Some("a".repeat(40)),
        }
    );
    // An open request carries how it merges as its forge answered (M2, R-287, D28.32): the
    // checks are not read by `by_head`, so they say nothing.
    let conflicting = Pull {
        mergeable: Mergeable::Conflicts,
        ..pull(8006, State::Open)
    };
    assert_eq!(
        answered(Kind::GitLab, Ok(Some(conflicting))),
        Request::Open {
            number: 8006,
            mergeable: Mergeable::Conflicts,
            checks: Checks::None,
            head: Some("a".repeat(40)),
        }
    );
    assert_eq!(answered(Kind::GitHub, Ok(None)), Request::None);

    // A merged and a closed request read as before, with the ref their forge keeps the head at.
    assert_eq!(
        answered(
            Kind::GitHub,
            Ok(Some(pull(7, State::Merged { commit: None })))
        ),
        Request::Merged {
            number: 7,
            head: "a".repeat(40),
            head_ref: "refs/pull/7/head".to_owned(),
            base: Some("main".to_owned()),
        }
    );
    assert_eq!(
        answered(Kind::GitLab, Ok(Some(pull(9, State::Closed)))),
        Request::Closed {
            number: 9,
            head: "a".repeat(40),
            head_ref: "refs/merge-requests/9/head".to_owned(),
        }
    );
    assert_eq!(
        answered(
            Kind::GitHub,
            Err(crate::forge::ForgeError::new("offline".to_owned()))
        ),
        Request::Unasked("offline".into())
    );
}

/// A backend over one recorded answer to `path`.
fn over(kind: Kind, path: &str, out: serde_json::Value) -> Box<dyn crate::forge::ForgeBackend> {
    let text = serde_json::json!({"source": "a test's answer", "exchanges": [
        {"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
         "reply": {"code": 0, "out": out.to_string()}}]});
    let recorded =
        std::sync::Arc::new(crate::forge::recorded::Recorded::parse(&text.to_string()).unwrap());
    crate::forge::Forge::default_of(kind).backend_over(recorded)
}

#[test]
fn each_forge_reads_the_base_a_request_merged_into() {
    // R-065: GitHub's `base.ref`, GitLab's `target_branch`.
    let head = "b".repeat(40);
    let github = over(
        Kind::GitHub,
        "repos/acme/api/pulls?state=all&head=acme:lane&per_page=1",
        serde_json::json!([{"number": 7, "html_url": "https://github.com/acme/api/pull/7",
            "state": "closed", "merged_at": "2026-11-30T09:00:00Z",
            "head": {"sha": head, "ref": "lane", "repo": {"full_name": "acme/api"}},
            "base": {"ref": "release"}}]),
    );
    let asked = github
        .by_head(&crate::forge::Caller::command(), "acme/api", "lane")
        .unwrap();
    assert_eq!(
        answered(Kind::GitHub, Ok(asked)),
        Request::Merged {
            number: 7,
            head: head.clone(),
            head_ref: "refs/pull/7/head".to_owned(),
            base: Some("release".to_owned()),
        }
    );
    let gitlab = over(
        Kind::GitLab,
        "projects/acme%2Fapi/merge_requests?source_branch=lane&state=all&per_page=100",
        serde_json::json!([{"iid": 9, "web_url": "https://gitlab.com/acme/api/-/merge_requests/9",
            "state": "merged", "sha": head, "source_project_id": 1, "target_project_id": 1,
            "target_branch": "release"}]),
    );
    let asked = gitlab
        .by_head(&crate::forge::Caller::command(), "acme/api", "lane")
        .unwrap();
    assert_eq!(
        answered(Kind::GitLab, Ok(asked)),
        Request::Merged {
            number: 9,
            head,
            head_ref: "refs/merge-requests/9/head".to_owned(),
            base: Some("release".to_owned()),
        }
    );
}

/// A cache on a virtual clock, clone `api` of `alpha` bound to `acme/api` on github.com, with
/// `answers` kept by branch: never the real clock (R-606).
fn cache_with(
    answers: &[(&str, Request)],
) -> (
    RequestCache,
    std::sync::Arc<crate::forge::budget::VirtualClock>,
) {
    let clock = std::sync::Arc::new(crate::forge::budget::VirtualClock::new(
        1_800_000_000_000,
        0,
    ));
    let cache = RequestCache::new(std::sync::Arc::clone(&clock) as _);
    cache.bind("alpha", "api", Kind::GitHub, "github.com", "acme/api");
    for (branch, answer) in answers {
        cache.keep(
            CacheKey::new(Kind::GitHub, "github.com", "acme/api", branch),
            answer.clone(),
        );
    }
    (cache, clock)
}

fn open_as(number: u64, mergeable: Mergeable) -> Request {
    open_at(number, mergeable, None)
}

fn open_at(number: u64, mergeable: Mergeable, head: Option<&str>) -> Request {
    Request::Open {
        number,
        mergeable,
        checks: Checks::None,
        head: head.map(str::to_owned),
    }
}

fn merging(number: u64, mergeable: Mergeable, head: Option<&str>) -> Merging {
    Merging {
        number,
        mergeable,
        head: head.map(str::to_owned),
    }
}

/// **The cache names the open requests it keeps of a clone's repo** (#8855): each `Open`
/// answer's number and how it merges, and nothing for a merged one, one past its day, or a
/// clone never bound.
#[test]
fn the_cache_names_the_open_requests_it_keeps_of_a_clone_s_repo() {
    let (cache, clock) = cache_with(&[
        ("lane", open_as(7, Mergeable::Clean)),
        ("fix", open_as(8, Mergeable::Unknown)),
        (
            "gone",
            Request::Merged {
                number: 3,
                head: "a".repeat(40),
                head_ref: "refs/pull/3/head".to_owned(),
                base: None,
            },
        ),
    ]);
    let mut opens = cache.opens("alpha", "api");
    opens.sort_unstable_by_key(|(number, _)| *number);
    assert_eq!(opens, [(7, Mergeable::Clean), (8, Mergeable::Unknown)]);
    assert_eq!(cache.opens("alpha", "web"), [], "a clone never bound");

    clock.advance(u64::try_from(NEGATIVE_LASTS.as_millis()).unwrap());
    assert_eq!(
        cache.opens("alpha", "api"),
        [],
        "an open answer past its day"
    );
}

/// **One read of the forge says how each open request merges** (#8855, R-287): a number it
/// names takes its word and the head it names; one it names nothing for, and every one after a
/// read that failed (an empty answer), is Unknown and never Clean, its head as it was. Each
/// answer still ends a day from its `by_head`.
#[test]
fn a_read_s_word_is_kept_and_a_missing_one_is_unknown_never_clean() {
    let (cache, clock) = cache_with(&[
        ("lane", open_as(7, Mergeable::Unknown)),
        ("fix", open_as(8, Mergeable::Clean)),
    ]);
    let key = |branch| CacheKey::new(Kind::GitHub, "github.com", "acme/api", branch);
    let sha = "1".repeat(40);
    let said =
        std::collections::BTreeMap::from([(7, merging(7, Mergeable::Conflicts, Some(&sha)))]);
    clock.advance(60_000);
    cache.merging("alpha", "api", &said);
    assert_eq!(
        cache.answer(&key("lane")),
        Some(open_at(7, Mergeable::Conflicts, Some(&sha)))
    );
    assert_eq!(
        cache.answer(&key("fix")),
        Some(open_as(8, Mergeable::Unknown)),
        "a request the read names nothing for is Unknown, never Clean"
    );

    cache.merging("alpha", "api", &std::collections::BTreeMap::new());
    assert_eq!(
        cache.answer(&key("lane")),
        Some(open_at(7, Mergeable::Unknown, Some(&sha))),
        "a read that failed makes every open request Unknown"
    );

    clock.advance(u64::try_from(NEGATIVE_LASTS.as_millis()).unwrap() - 60_000);
    assert_eq!(
        cache.answer(&key("lane")),
        None,
        "the word moves nothing of when the open answer was read"
    );
}

/// **An answer asked across a forget is not kept** (#9505): a fresh run's `by_head` in flight
/// while a push drops the branch's answer would otherwise keep what it read before the push
/// ("no request") for a day. The run is still answered; only the keeping is refused, so the next
/// fresh run asks again.
#[test]
fn an_answer_asked_while_its_branch_was_forgotten_is_answered_and_not_kept() {
    let (cache, _clock) = cache_with(&[]);
    let key = CacheKey::new(Kind::GitHub, "github.com", "acme/api", "lane");
    let ask = |_: &str, _: &str, _: &str| {
        // The push lands while the read is out.
        cache.forget(&key);
        Request::None
    };
    let forges = Forges::cached(&ask, &cache);
    assert_eq!(forges.ask("alpha", "api", "lane"), Request::None);
    assert_eq!(
        cache.answer(&key),
        None,
        "the read from before the push is not kept"
    );

    // A read with no forget across it is kept as before.
    let ask = |_: &str, _: &str, _: &str| Request::None;
    let forges = Forges::cached(&ask, &cache);
    assert_eq!(forges.ask("alpha", "api", "lane"), Request::None);
    assert_eq!(cache.answer(&key), Some(Request::None));
}
