// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What one read of a merge's head tells the decision** (#10647): the request's number and the
//! branch it merges into come with the head, in the read the merge already makes. A merge whose
//! read does not say one of them, or does not come back in time, is held.
//!
//! The whole lookup runs, over a forge that answers only the fields a query names. GitLab's
//! `targetBranch` is GitLab's documented field, not yet seen in a live answer.

use super::*;
use crate::forge::createdbranches::{AtMerge, OwnedTip, Standing};
use crate::forge::proxy::{ChatPolicy, Decision, ForgeRepoId, MergeHeldBy, Merging};
use crate::forge::transport::{Endpoint, NoAnswer};

/// The request each forge has, and the branch it merges into.
const NUMBER: u64 = 7;
const BASE: &str = "release/2";

/// A forge with one request, as `pull` (its GraphQL fields), read by node id or by number.
struct OneRequest {
    pull: serde_json::Value,
    /// Whether the read of the head runs past its limit.
    late: bool,
    /// How long each read of the head was given.
    head_reads: Mutex<Vec<Duration>>,
}

impl Transport for OneRequest {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        assert_eq!(call.endpoint, Endpoint::Graphql, "{call:?}");
        let query = call
            .fields
            .iter()
            .find_map(|field| match field {
                Field::Text(name, value) if name == "query" => Some(value.as_str()),
                _ => None,
            })
            .expect("a document");
        if query.contains("headRefOid") || query.contains("diffHeadSha") {
            self.head_reads.lock().unwrap().push(call.timeout);
            if self.late {
                return Err(NoAnswer::Timeout("timed out".to_owned()));
            }
        }
        // As a forge answers: the fields the document names, and no other.
        let named: Vec<&str> = query
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .collect();
        let mut pull = self.pull.clone();
        pull.as_object_mut()
            .unwrap()
            .retain(|field, _| named.contains(&field.as_str()));
        let answer = serde_json::json!({ "data": {
            "node": pull.clone(),
            "repository": { "pullRequest": pull.clone() },
            "project": { "mergeRequest": pull },
        }});
        Ok(Reply::of(0, answer.to_string(), String::new()))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// GitHub's request [`NUMBER`], whose head the forge deletes once merged where `deletes`.
fn github(deletes: bool) -> serde_json::Value {
    serde_json::json!({
        "__typename": "PullRequest",
        "number": NUMBER,
        "headRefName": "work",
        "headRefOid": HEAD,
        "headRepository": { "nameWithOwner": "acme/widgets" },
        "baseRefName": BASE,
        "repository": { "nameWithOwner": "acme/widgets", "deleteBranchOnMerge": deletes },
    })
}

/// GitLab's, as [`github`].
fn gitlab(deletes: bool) -> serde_json::Value {
    serde_json::json!({
        "iid": NUMBER.to_string(),
        "sourceBranch": "work",
        "diffHeadSha": HEAD,
        "sourceProject": { "fullPath": "acme/widgets" },
        "targetBranch": BASE,
        "forceRemoveSourceBranch": deletes,
        "shouldRemoveSourceBranch": false,
    })
}

/// A merge of the one request, pinned to [`HEAD`], in each form a chat sends it.
fn merges(kind: Kind) -> Vec<(&'static str, RequestHead, Vec<u8>)> {
    let json = |head: RequestHead| head.with_content_type(Some("application/json"));
    let graphql = |query: String| {
        serde_json::to_vec(&serde_json::json!({ "query": query })).expect("a document")
    };
    match kind {
        Kind::GitHub => {
            let by_id = |name: &'static str| {
                (
                    name,
                    json(RequestHead::new("POST", "api.github.com", 443, "/graphql")),
                    graphql(format!(
                        "mutation{{ {name}(input:{{pullRequestId:\"PR_mine\", \
                         expectedHeadOid:\"{HEAD}\"}}){{ clientMutationId }} }}"
                    )),
                )
            };
            vec![
                (
                    "PUT pulls/7/merge",
                    json(RequestHead::new(
                        "PUT",
                        "api.github.com",
                        443,
                        "/repos/acme/widgets/pulls/7/merge",
                    )),
                    format!(r#"{{"sha":"{HEAD}"}}"#).into_bytes(),
                ),
                by_id("mergePullRequest"),
                by_id("enqueuePullRequest"),
            ]
        }
        Kind::GitLab => vec![
            (
                "PUT merge_requests/7/merge",
                json(RequestHead::new(
                    "PUT",
                    "gitlab.com",
                    443,
                    "/api/v4/projects/7/merge_requests/7/merge",
                )),
                format!(r#"{{"sha":"{HEAD}"}}"#).into_bytes(),
            ),
            (
                "mergeRequestAccept",
                json(RequestHead::new("POST", "gitlab.com", 443, "/api/graphql")),
                graphql(format!(
                    "mutation{{ mergeRequestAccept(input:{{projectPath:\"acme/widgets\", \
                     iid:\"7\", sha:\"{HEAD}\"}}){{ errors }} }}"
                )),
            ),
        ],
    }
}

/// What the decision was told of the request as it asked how the chat stands to its head.
type Told = Vec<(Option<u64>, Option<String>)>;

/// The decision on `merge` where the forge holds `pull`, what it was told of the request, and
/// how long each read of the head was given, and what the merge came to. The head is the chat's own push.
fn decided(
    kind: Kind,
    merge: &(&'static str, RequestHead, Vec<u8>),
    pull: serde_json::Value,
    late: bool,
) -> (Decision, Told, Vec<Duration>, Merging) {
    let host = match kind {
        Kind::GitHub => "github.com",
        Kind::GitLab => "gitlab.com",
    };
    let repo = AllowedRepo::new(kind, host, 443, "acme/widgets", "main")
        .unwrap()
        .with_forge_id(ForgeRepoId::for_a_test(7));
    let forge = Arc::new(OneRequest {
        pull,
        late,
        head_reads: Mutex::default(),
    });
    let reach: Reach = {
        let forge = forge.clone();
        Arc::new(move |_, _| Ok(forge.clone() as Arc<dyn Transport>))
    };
    let objects = RunObjects::new(
        ChatId::new("run-1"),
        vec![repo.clone()],
        Arc::new(ForgeLookup::over(Arc::new(Person), reach)),
    );
    let told: Arc<Mutex<Told>> = Arc::default();
    let policy = {
        let told = told.clone();
        ChatPolicy::new(vec![repo]).with_standing(Arc::new(move |head| {
            told.lock()
                .unwrap()
                .push((head.request, head.base_ref.map(str::to_owned)));
            let own = Standing::Own(OwnedTip {
                tip: HEAD.to_owned(),
                fast_forward_only: false,
                given: false,
            });
            AtMerge::vouched_by(own, "01JB0000000000000000000009")
        }))
    };
    let (_, head, body) = merge;
    let (decision, merging) = policy.decide_merging(head, body, &objects);
    let told = told.lock().unwrap().clone();
    let reads = forge.head_reads.lock().unwrap().clone();
    (decision, told, reads, merging)
}

/// A forge's request, whose head it deletes once merged where the flag says so.
type Pull = fn(bool) -> serde_json::Value;

const FORGES: [(Kind, Pull); 2] = [(Kind::GitHub, github), (Kind::GitLab, gitlab)];

#[test]
fn a_merges_one_read_of_its_head_names_the_request_and_the_branch_it_merges_into() {
    for (kind, pull) in FORGES {
        for merge in merges(kind) {
            let (decision, told, reads, merging) = decided(kind, &merge, pull(true), false);
            assert_eq!(
                told,
                [(Some(NUMBER), Some(BASE.to_owned()))],
                "{}: {merging:?}",
                merge.0
            );
            assert!(matches!(decision, Decision::Allow(_)), "{}", merge.0);
            assert_eq!(reads.len(), 1, "{}: no second read", merge.0);
        }
    }
}

/// The head is the chat's own and the forge keeps it once merged, so nothing else holds these.
#[test]
fn a_merge_whose_read_does_not_say_the_base_is_held() {
    for (kind, pull) in FORGES {
        for merge in merges(kind) {
            for unsaid in [serde_json::Value::Null, "".into()] {
                let mut pull = pull(false);
                let base = match kind {
                    Kind::GitHub => "baseRefName",
                    Kind::GitLab => "targetBranch",
                };
                assert!(pull[base].is_string());
                pull[base] = unsaid;
                let (decision, _, _, merging) = decided(kind, &merge, pull, false);
                assert_eq!(
                    decision,
                    Decision::Refuse(Refusal::Merge),
                    "{} is carried into a base nobody read",
                    merge.0
                );
                assert_eq!(
                    merging,
                    Merging::Held(MergeHeldBy::HeadUnread),
                    "{}",
                    merge.0
                );
            }
        }
    }
}

/// A merge by node id names no number, so only the read can say it.
#[test]
fn a_merge_by_node_id_whose_read_does_not_say_the_number_is_held() {
    for merge in &merges(Kind::GitHub)[1..] {
        let mut pull = github(false);
        pull["number"] = serde_json::Value::Null;
        let (decision, _, _, merging) = decided(Kind::GitHub, merge, pull, false);
        assert_eq!(
            decision,
            Decision::Refuse(Refusal::Merge),
            "{} is carried for a request nobody read",
            merge.0
        );
        assert_eq!(
            merging,
            Merging::Held(MergeHeldBy::HeadUnread),
            "{}",
            merge.0
        );
    }
}

/// The read has the route's own limit for one read, and one that runs out is no answer.
#[test]
fn a_merge_whose_read_runs_past_the_routes_limit_is_held() {
    for (kind, pull) in FORGES {
        for merge in merges(kind) {
            let (decision, told, reads, merging) = decided(kind, &merge, pull(false), true);
            assert_eq!(reads, [Duration::from_secs(10)], "{}", merge.0);
            assert_eq!(decision, Decision::Refuse(Refusal::Merge), "{}", merge.0);
            assert_eq!(
                merging,
                Merging::Held(MergeHeldBy::HeadUnread),
                "{}",
                merge.0
            );
            assert!(told.is_empty(), "{}", merge.0);
        }
    }
}
