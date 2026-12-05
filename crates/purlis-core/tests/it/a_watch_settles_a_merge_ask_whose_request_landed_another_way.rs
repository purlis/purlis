// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge-hold watch settles an ask whose request landed another way** (#9038): a chat's
//! held merge raised an ask, then the request was queued or merged by another road (a pinned
//! resend under `guards.merge=log`, a person on the forge). The watch reads, at the ask's own
//! head, whether the forge has the request queued or merged, and where it has, the ask goes
//! with the reason said, and the watch neither merges nor queues anything. A request at another
//! head is asked again there, as before. The backends are purlis's own GitHub and GitLab
//! clients over a recorded transport (`purlis_core::forge::recorded`), which answers only the
//! calls recorded here, so any merge or enqueue would fail the read and stay unspent.

use std::cell::Cell;
use std::sync::Arc;

use purlis_core::eventlog::stops::AskAnswered;
use purlis_core::forge::pr::Landing;
use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::{Forge, Kind};
use purlis_core::mergehold::{self, HeadMoved, Holds, MergeKey, Watched};
use serde_json::{Value, json};

const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";
const MOVED: &str = "8c3d1a7e2f9b4c6d0e5a1b2c3d4e5f60718293a4";

fn key(head: &str) -> MergeKey {
    MergeKey {
        repo: "acme/api".try_into().unwrap(),
        number: 12,
        head: head.try_into().unwrap(),
        base: "main".try_into().unwrap(),
    }
}

fn rest(path: &str, code: i32, out: Value, err: &str) -> Value {
    json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
           "reply": {"code": code, "out": out.to_string(), "err": err}})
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

fn gitlab_request(state: &str, sha: &str) -> Value {
    rest(
        "projects/acme%2Fapi/merge_requests/12",
        0,
        json!({"iid": 12, "state": state, "sha": sha, "target_branch": "main"}),
        "",
    )
}

/// What the forge said of the request, as a merge ask shows it.
fn facts() -> mergehold::Facts {
    mergehold::Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: purlis_core::forge::checks::Checks {
            total: Some(1),
            ci: purlis_core::forge::checks::Ci::Passed,
            why: None,
            failed: Vec::new(),
        },
        ruleset: mergehold::Ruleset::None,
        approved_by: None,
        squash: false,
        read_at: 40,
    }
}

/// One watch tick of chat 4's ask at `HEAD` through `kind`'s backend over `exchanges`, `read`
/// answering where the request stands: what it found, the asks left, whether `read` was asked,
/// and the calls not made.
fn watched(
    kind: Kind,
    exchanges: Vec<Value>,
    read: Option<(MergeKey, mergehold::Facts)>,
) -> (Vec<Watched>, Holds, bool, Vec<String>) {
    let text = json!({"source": "#9038's watch", "exchanges": exchanges});
    let transport = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = Forge::default_of(kind).backend_over(transport.clone());
    let holds = Holds::default();
    holds.raise(4, key(HEAD), facts(), 1_000);
    let asked = Cell::new(false);
    let found = holds.watch(
        &|key| mergehold::landed(backend.as_ref(), "acme/api", key),
        &|_| {
            asked.set(true);
            read.clone()
        },
    );
    let unspent = transport
        .unspent()
        .iter()
        .map(|call| serde_json::to_string(call).unwrap())
        .collect();
    (found, holds, asked.get(), unspent)
}

fn settled(landing: Landing) -> Vec<Watched> {
    vec![Watched::Settled {
        session: 4,
        key: key(HEAD),
        landing,
    }]
}

#[test]
fn a_request_enqueued_out_of_band_on_github_settles_its_ask_at_the_next_tick() {
    purlis_core::unsteered!();
    let pull = json!({"merged": false, "closed": false, "headRefOid": HEAD, "mergeQueueEntry": {"state": "QUEUED"}});
    let (found, holds, read, unspent) = watched(Kind::GitHub, vec![github_landing(pull)], None);
    assert_eq!(found, settled(Landing::Queued));
    assert!(holds.every().is_empty(), "the ask went");
    assert!(!read, "a settled ask is not read again");
    assert_eq!(unspent, Vec::<String>::new());
    assert_eq!(
        serde_json::to_value(AskAnswered::settled_by_the_forge(Landing::Queued)).unwrap(),
        json!({"ask": "hold", "answer": "already_queued", "by": "forge"}),
        "the reason the Chat log is told"
    );
}

#[test]
fn a_request_merged_out_of_band_on_github_settles_its_ask_at_the_next_tick() {
    purlis_core::unsteered!();
    let pull = json!({"merged": true, "closed": true, "headRefOid": HEAD, "mergeQueueEntry": null});
    let (found, holds, read, unspent) = watched(Kind::GitHub, vec![github_landing(pull)], None);
    assert_eq!(found, settled(Landing::Merged));
    assert!(holds.every().is_empty());
    assert!(!read);
    assert_eq!(unspent, Vec::<String>::new());
    assert_eq!(
        serde_json::to_value(AskAnswered::settled_by_the_forge(Landing::Merged)).unwrap(),
        json!({"ask": "hold", "answer": "already_merged", "by": "forge"}),
    );
}

#[test]
fn a_merge_request_merged_out_of_band_on_gitlab_settles_its_ask() {
    purlis_core::unsteered!();
    let (found, holds, read, unspent) =
        watched(Kind::GitLab, vec![gitlab_request("merged", HEAD)], None);
    assert_eq!(found, settled(Landing::Merged));
    assert!(holds.every().is_empty());
    assert!(!read);
    assert_eq!(unspent, Vec::<String>::new());
}

#[test]
fn a_merge_request_on_its_gitlab_merge_train_settles_its_ask_as_queued() {
    purlis_core::unsteered!();
    let car = rest(
        "projects/acme%2Fapi/merge_trains/merge_requests/12",
        0,
        json!({"id": 7, "merge_request": {"iid": 12}, "status": "fresh",
               "target_branch": "main"}),
        "",
    );
    let (found, holds, _, unspent) = watched(
        Kind::GitLab,
        vec![gitlab_request("opened", HEAD), car],
        None,
    );
    assert_eq!(found, settled(Landing::Queued));
    assert!(holds.every().is_empty());
    assert_eq!(unspent, Vec::<String>::new());
}

#[test]
fn an_open_merge_request_on_no_gitlab_train_keeps_its_ask() {
    purlis_core::unsteered!();
    let no_car = rest(
        "projects/acme%2Fapi/merge_trains/merge_requests/12",
        1,
        Value::Null,
        "HTTP 404 (HTTP 404)",
    );
    let (found, holds, read, unspent) = watched(
        Kind::GitLab,
        vec![gitlab_request("opened", HEAD), no_car],
        Some((key(HEAD), facts())),
    );
    assert!(found.is_empty(), "nothing to redraw: {found:?}");
    assert_eq!(holds.every().len(), 1, "the ask still waits");
    assert!(read, "read as before");
    assert_eq!(unspent, Vec::<String>::new());
}

#[test]
fn a_request_queued_at_another_head_is_asked_again_there_as_before() {
    purlis_core::unsteered!();
    let pull = json!({"merged": false, "closed": false, "headRefOid": MOVED,
                      "mergeQueueEntry": {"state": "QUEUED"}});
    let (found, holds, read, unspent) = watched(
        Kind::GitHub,
        vec![github_landing(pull)],
        Some((key(MOVED), facts())),
    );
    assert!(read);
    assert_eq!(
        found,
        [Watched::Moved(HeadMoved {
            session: 4,
            was: key(HEAD),
            now: key(MOVED),
        })]
    );
    let left: Vec<MergeKey> = holds.every().into_iter().map(|one| one.key).collect();
    assert_eq!(
        left,
        [key(MOVED)],
        "asked again at the new head, not settled"
    );
    assert_eq!(unspent, Vec::<String>::new());
}

#[test]
fn a_landing_the_forge_does_not_answer_keeps_the_ask_as_today() {
    purlis_core::unsteered!();
    let (found, holds, read, _) = watched(Kind::GitHub, vec![], Some((key(HEAD), facts())));
    assert!(found.is_empty());
    assert_eq!(holds.every().len(), 1);
    assert!(read);
}
