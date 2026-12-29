// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's merge asks leave its count once their requests are done** (#8659): a chat may
//! have [`mergehold::AT_MOST_PER_CHAT`] merge asks waiting, and a request merged, queued or
//! closed without merging another way leaves nothing for the person to press. The merge-hold
//! watch settles such an ask at its next tick (#9038), so the chat's slot is free again and its
//! next held merge raises an ask instead of being refused. The forge is purlis's own GitHub and
//! GitLab clients over a recorded transport (`purlis_core::forge::recorded`), which answers only
//! the calls recorded here.

use std::sync::Arc;

use purlis_core::eventlog::stops::AskAnswered;
use purlis_core::forge::pr::Landing;
use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::{Forge, Kind};
use purlis_core::mergehold::{self, Holds, MergeKey, Raised, Watched};
use serde_json::{Value, json};

const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";
const MOVED: &str = "8c3d1a7e2f9b4c6d0e5a1b2c3d4e5f60718293a4";

/// The chat whose asks are counted.
const CHAT: u32 = 4;

fn key(number: u64, head: &str) -> MergeKey {
    MergeKey {
        repo: "acme/api".try_into().unwrap(),
        number,
        head: head.try_into().unwrap(),
        base: "main".try_into().unwrap(),
    }
}

fn facts() -> mergehold::Facts {
    mergehold::Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: purlis_core::forge::checks::Checks {
            total: Some(1),
            ci: purlis_core::forge::checks::Ci::Passed,
            why: None,
            failed: Vec::new(),
            each: Vec::new(),
        },
        ruleset: mergehold::Ruleset::None,
        gaps: String::new(),
        approved_by: None,
        squash: false,
        read_at: 40,
        required: purlis_core::forge::checks::Required::Unnamed,
        reviews_read: true,
        skips_checks: None,
    }
}

/// GitHub's answer to the watch's one GraphQL read of request 12.
fn github_landing(pull: Value) -> Value {
    json!({"call": {"endpoint": "graphql", "fields": [
                {"text": ["query", include_str!("../../src/forge/github/queries/landing.graphql")]},
                {"text": ["owner", "acme"]},
                {"text": ["name", "api"]},
                {"typed": ["number", "12"]}]},
           "reply": {"code": 0,
                     "out": json!({"data": {"repository": {"pullRequest": pull}}}).to_string(),
                     "err": ""}})
}

/// GitLab's answer to the watch's read of merge request 12.
fn gitlab_request(state: &str, sha: &str) -> Value {
    json!({"call": {"endpoint": {"rest": {"method": null,
                                          "path": "projects/acme%2Fapi/merge_requests/12"}},
                    "fields": []},
           "reply": {"code": 0,
                     "out": json!({"iid": 12, "state": state, "sha": sha,
                                   "target_branch": "main"}).to_string(),
                     "err": ""}})
}

/// Chat [`CHAT`] at its cap, with asks for requests 12, 13 and 14 at [`HEAD`], and one watch
/// tick through `kind`'s backend over `exchanges`, which say where request 12 stands; 13 and
/// 14 are open. Answers what the tick found, the asks, and the calls not made.
fn at_the_cap_then_watched(kind: Kind, exchanges: Vec<Value>) -> (Vec<Watched>, Holds, usize) {
    let text = json!({"source": "#8659's count", "exchanges": exchanges});
    let transport = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = Forge::default_of(kind).backend_over(transport.clone());
    let holds = Holds::default();
    for number in [12, 13, 14] {
        assert_eq!(
            holds.raise(CHAT, key(number, HEAD), facts(), 1_000),
            Raised::New
        );
    }
    assert_eq!(
        holds.raise(CHAT, key(15, HEAD), facts(), 1_001),
        Raised::TooMany,
        "the chat is at its cap of {}",
        mergehold::AT_MOST_PER_CHAT
    );
    let found = holds.watch(
        &|_, key| {
            if key.number == 12 {
                mergehold::landed(backend.as_ref(), "acme/api", key)
            } else {
                Some(Landing::Open)
            }
        },
        &|_, key| Some((key.clone(), facts())),
    );
    let unspent = transport.unspent().len();
    (found, holds, unspent)
}

/// The answer the Chat log is told of the one ask the tick settled, which must be request 12's.
fn settled_answer(found: &[Watched]) -> Value {
    let [
        Watched::Settled {
            session,
            key,
            landing,
        },
    ] = found
    else {
        panic!("the tick settled no one ask: {found:?}");
    };
    assert_eq!((*session, key.number), (CHAT, 12));
    serde_json::to_value(AskAnswered::settled_by_the_forge(*landing)).unwrap()
}

/// What is left waiting for the chat, by request.
fn waiting(holds: &Holds) -> Vec<u64> {
    let mut numbers: Vec<u64> = holds
        .every()
        .into_iter()
        .filter(|one| one.session == CHAT)
        .map(|one| one.key.number)
        .collect();
    numbers.sort_unstable();
    numbers
}

#[test]
fn a_request_merged_out_of_band_frees_its_chats_slot_for_the_next_merge_ask() {
    purlis_core::unsteered!();
    let pull = json!({"merged": true, "closed": true, "headRefOid": HEAD, "baseRefName": "main",
                      "mergeQueueEntry": null});
    let (found, holds, unspent) = at_the_cap_then_watched(Kind::GitHub, vec![github_landing(pull)]);
    assert_eq!(unspent, 0, "the one read was made");
    assert_eq!(
        settled_answer(&found),
        json!({"ask": "hold", "answer": "already_merged", "by": "forge"})
    );
    assert_eq!(waiting(&holds), [13, 14], "the merged request's ask went");
    assert_eq!(
        holds.raise(CHAT, key(15, HEAD), facts(), 1_002),
        Raised::New,
        "the chat's next held merge is asked, not refused"
    );
}

#[test]
fn a_request_closed_unmerged_on_github_frees_its_chats_slot_for_the_next_merge_ask() {
    purlis_core::unsteered!();
    let pull = json!({"merged": false, "closed": true, "headRefOid": HEAD, "baseRefName": "main",
                      "mergeQueueEntry": null});
    let (found, holds, unspent) = at_the_cap_then_watched(Kind::GitHub, vec![github_landing(pull)]);
    assert_eq!(unspent, 0, "the one read was made");
    assert_eq!(
        settled_answer(&found),
        json!({"ask": "hold", "answer": "already_closed", "by": "forge"})
    );
    assert_eq!(waiting(&holds), [13, 14], "the closed request's ask went");
    assert_eq!(
        holds.raise(CHAT, key(15, HEAD), facts(), 1_002),
        Raised::New
    );
}

#[test]
fn a_request_closed_at_another_head_on_github_is_settled_and_not_asked_again() {
    purlis_core::unsteered!();
    let pull = json!({"merged": false, "closed": true, "headRefOid": MOVED, "baseRefName": "main",
                      "mergeQueueEntry": null});
    let (found, holds, _) = at_the_cap_then_watched(Kind::GitHub, vec![github_landing(pull)]);
    assert_eq!(
        settled_answer(&found),
        json!({"ask": "hold", "answer": "already_closed", "by": "forge"}),
        "nothing is left to merge at any head"
    );
    assert_eq!(waiting(&holds), [13, 14]);
}

#[test]
fn a_merge_request_closed_unmerged_on_gitlab_frees_its_chats_slot_for_the_next_merge_ask() {
    purlis_core::unsteered!();
    let (found, holds, unspent) =
        at_the_cap_then_watched(Kind::GitLab, vec![gitlab_request("closed", HEAD)]);
    assert_eq!(unspent, 0, "no train is read for a closed request");
    assert_eq!(
        settled_answer(&found),
        json!({"ask": "hold", "answer": "already_closed", "by": "forge"})
    );
    assert_eq!(waiting(&holds), [13, 14]);
    assert_eq!(
        holds.raise(CHAT, key(15, HEAD), facts(), 1_002),
        Raised::New
    );
}

#[test]
fn an_open_request_keeps_its_chats_slot() {
    purlis_core::unsteered!();
    let pull = json!({"merged": false, "closed": false, "headRefOid": HEAD, "baseRefName": "main",
                      "mergeQueueEntry": null});
    let (found, holds, _) = at_the_cap_then_watched(Kind::GitHub, vec![github_landing(pull)]);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(waiting(&holds), [12, 13, 14]);
    assert_eq!(
        holds.raise(CHAT, key(15, HEAD), facts(), 1_002),
        Raised::TooMany
    );
}
