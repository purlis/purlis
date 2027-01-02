// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10651: **a merge is carried without the person only pinned to the forge's head now, and only
//! where the merging chat pushed that head or a task it started did**, whether the forge deletes
//! the head once merged or keeps it.
//!
//! The route reads how the chat stands to the head from the app; here a test says it, and says a
//! *ready* counts for every one, so that nothing here is held or refused for want of a vouch. The app's
//! own records behind that answer are read in `a_chat_owns_only_a_branch_it_cut.rs`. Every rule is
//! asked of each way a merge is sent: REST, GraphQL and the merge queue, on both forges.

use std::sync::{Arc, Mutex};

use purlis_core::enforcement::Mode;
use purlis_core::forge::createdbranches::{AtMerge, NotOwned, OwnedTip, Standing};
use purlis_core::forge::mergestance::PolicyMergeStance;
use purlis_core::forge::proxy::{ChatId, HeldSink, Outcome, Refusal};
use purlis_core::heldact::Requested;

use crate::support::forge_proxy::{ObjectsWithHeads, Scene, VOUCHER, graphql, push_body};

const ID: u64 = 4242;
/// The head the forge says now.
const TIP: &str = "1111111111111111111111111111111111111111";
/// A whole commit id the forge does not say now.
const OTHER: &str = "abc1234def5678abc1234def5678abc1234def56";

/// Whether the forge deletes the head once merged, keeps it, or does not say.
const ARMS: [Option<bool>; 3] = [Some(true), Some(false), None];

struct Asks;

impl HeldSink for Asks {
    fn ask(&self, _: &ChatId, _: &Requested) -> String {
        "asked".to_owned()
    }
}

/// What the test changes between two requests of one open route.
#[derive(Clone)]
struct Now(Arc<Mutex<(Mode, Standing)>>);

impl Now {
    fn is(&self, mode: Mode, stands: &Standing) {
        *self.0.lock().unwrap() = (mode, stands.clone());
    }
}

/// chat-a's open route, where request 7 of `acme/app` (node `PR_7`) and of `group/proj` is from
/// `head_repo`'s branch `topic` at [`TIP`].
fn route(deletes: Option<bool>, fork: bool, now: &Now) -> Scene {
    let of = |repo: &'static str| if fork { "someone/fork" } else { repo };
    let mut objects = ObjectsWithHeads::default()
        .pull_at("acme/app", "PR_7", 7, of("acme/app"), "topic", TIP)
        .pull_at("group/proj", "MR_7", 7, of("group/proj"), "topic", TIP);
    if let Some(deletes) = deletes {
        objects = objects.deleting("acme/app", "PR_7", 7, deletes).deleting(
            "group/proj",
            "MR_7",
            7,
            deletes,
        );
    }
    let (mode, stands) = (now.0.clone(), now.0.clone());
    let stance = PolicyMergeStance::reading(move || mode.lock().unwrap().0, |_, _| {});
    Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
        proxy
            .with_tips(Arc::new(|_, _, _| None))
            .with_standing(Arc::new(move |_| {
                AtMerge::vouched_by(stands.lock().unwrap().1.clone(), VOUCHER)
            }))
            .with_held(Box::new(Asks))
            .with_merge_stance(Arc::new(stance))
    })
}

fn at(mode: Mode, stands: &Standing) -> Now {
    Now(Arc::new(Mutex::new((mode, stands.clone()))))
}

fn own(tip: &str) -> Standing {
    Standing::Own(OwnedTip {
        tip: tip.to_owned(),
        fast_forward_only: false,
        given: false,
    })
}

fn by_the_persons_allow() -> Standing {
    Standing::Own(OwnedTip {
        tip: TIP.to_owned(),
        fast_forward_only: true,
        given: false,
    })
}

fn by_a_give() -> Standing {
    Standing::Own(OwnedTip {
        tip: TIP.to_owned(),
        fast_forward_only: true,
        given: true,
    })
}

fn a_tasks(tip: &str) -> Standing {
    Standing::RunningTask(tip.to_owned())
}

struct Way {
    what: &'static str,
    method: &'static str,
    host: &'static str,
    target: &'static str,
    body: Vec<u8>,
}

/// Each way a merge is sent, pinned to `pin`.
fn ways(pin: &str) -> [Way; 5] {
    let query = |what, host, target, document: String| Way {
        what,
        method: "POST",
        host,
        target,
        body: graphql(&document, serde_json::json!({})),
    };
    let on_github = |what, mutation: &str| {
        query(
            what,
            "api.github.com",
            "/graphql",
            format!(
                "mutation{{ {mutation}(input:{{pullRequestId:\"PR_7\", expectedHeadOid:\"{pin}\"}}){{ clientMutationId }} }}"
            ),
        )
    };
    let rest = |what, host, target| Way {
        what,
        method: "PUT",
        host,
        target,
        body: format!(r#"{{"sha":"{pin}"}}"#).into_bytes(),
    };
    [
        rest(
            "github rest merge",
            "api.github.com",
            "/repos/acme/app/pulls/7/merge",
        ),
        on_github("github merge", "mergePullRequest"),
        on_github("github enqueue", "enqueuePullRequest"),
        rest(
            "gitlab rest merge",
            "gitlab.com",
            "/api/v4/projects/42/merge_requests/7/merge",
        ),
        query(
            "gitlab accept",
            "gitlab.com",
            "/api/graphql",
            format!(
                "mutation{{ mergeRequestAccept(input:{{projectPath:\"group/proj\", iid:\"7\", sha:\"{pin}\"}}){{ errors }} }}"
            ),
        ),
    ]
}

fn send(route: &Scene, way: &Way) -> Outcome {
    route.send(way.method, way.host, way.target, &way.body)
}

/// What a held merge's chat is told, or `None` where it was not held.
fn told(out: &Outcome) -> Option<&str> {
    match out {
        Outcome::Held(held) if held.refusal == Refusal::Merge => Some(&held.said),
        _ => None,
    }
}

/// Each way a merge of [`TIP`] is sent is held, on every arm, its answer ending with `says`.
fn held_saying(stands: &Standing, pin: &str, says: &str) {
    for deletes in ARMS {
        let route = route(deletes, false, &at(Mode::Log, stands));
        for way in ways(pin) {
            let out = send(&route, &way);
            assert!(
                told(&out).is_some_and(|said| said.ends_with(says)),
                "{stands:?} {deletes:?} {}: {out:?}",
                way.what
            );
        }
    }
}

/// **Who a merge is carried for, by how `guards.merge` runs** (design §3.1's table): `enforce`
/// holds every head; `log`, and `off` (which `open` runs it as), carry the chat's own and its own
/// task's, one step below, and hold every other.
#[test]
fn a_merge_is_carried_for_the_chats_own_head_or_its_own_tasks_and_for_no_other() {
    purlis_core::unsteered!();
    let heads = [
        ("its own", own(TIP), true),
        ("its running task's", a_tasks(TIP), true),
        ("one it was given", by_a_give(), true),
        ("one the person let it push", by_the_persons_allow(), false),
        (
            "one no chat pushed",
            Standing::Not(Some(NotOwned::Nobody)),
            false,
        ),
        (
            "another chat's",
            Standing::Not(Some(NotOwned::DoesNotCount)),
            false,
        ),
        ("one not known whose", Standing::Not(None), false),
    ];
    for mode in [Mode::Enforce, Mode::Log, Mode::Off] {
        for (whose, stands, may) in &heads {
            for deletes in ARMS {
                let route = route(deletes, false, &at(mode, stands));
                for way in ways(TIP) {
                    let out = send(&route, &way);
                    let case = format!("{mode:?}, {whose}, {deletes:?}, {}", way.what);
                    if !*may || mode == Mode::Enforce {
                        assert!(told(&out).is_some(), "{case}: {out:?}");
                        continue;
                    }
                    let Outcome::Forward(sent) = &out else {
                        panic!("{case}: {out:?}");
                    };
                    // The forge is given the pin to hold it to: GraphQL's document in its
                    // canonical form, or the body as the chat sent it.
                    let body = sent.body.as_deref().unwrap_or(&way.body);
                    assert!(
                        String::from_utf8_lossy(body).contains(TIP),
                        "{case}: sent with no pin"
                    );
                }
            }
        }
    }
}

#[test]
fn a_merge_pinned_to_another_commit_than_the_forges_head_is_held() {
    purlis_core::unsteered!();
    for stands in [own(TIP), own(OTHER), a_tasks(TIP)] {
        held_saying(
            &stands,
            OTHER,
            "Held whatever `guards.merge` says: the merge names another commit than the head the \
             forge has now.",
        );
    }
}

#[test]
fn a_merge_of_a_head_that_moved_since_the_recorded_push_is_held_and_says_so() {
    purlis_core::unsteered!();
    for stands in [
        own(OTHER),
        a_tasks(OTHER),
        Standing::Not(Some(NotOwned::MovedSince)),
    ] {
        held_saying(
            &stands,
            TIP,
            " Held whatever `guards.merge` says: the branch moved since the push purlis recorded. \
             Another push moved it, or purlis couldn't write down a push of this lineage's.",
        );
    }
}

/// A forge that keeps the head deletes nothing, so what holds the merge does not speak of that.
#[test]
fn a_merge_of_a_kept_head_is_held_without_a_word_of_deleting_it() {
    purlis_core::unsteered!();
    for (stands, fork) in [
        (by_the_persons_allow(), false),
        (Standing::Not(None), false),
        (own(TIP), true),
    ] {
        for (deletes, speaks_of_it) in [(Some(false), false), (Some(true), true)] {
            let route = route(deletes, fork, &at(Mode::Off, &stands));
            for way in ways(TIP) {
                let out = send(&route, &way);
                let said = told(&out).unwrap_or_else(|| panic!("{stands:?} {fork}: {out:?}"));
                assert!(said.contains("Held whatever `guards.merge` says"), "{said}");
                let speaks = said.contains("delete the head");
                assert!(!speaks || speaks_of_it, "{}: {said}", way.what);
            }
        }
    }
}

/// R-011: nothing is kept from one request to the next, so a tightening reaches a running chat at
/// its next call.
#[test]
fn an_open_route_decides_its_next_merge_by_what_is_so_then() {
    purlis_core::unsteered!();
    for deletes in ARMS {
        let now = at(Mode::Log, &own(TIP));
        let route = route(deletes, false, &now);
        for way in ways(TIP) {
            for (mode, stands, carried) in [
                (Mode::Log, own(TIP), true),
                (Mode::Log, Standing::Not(Some(NotOwned::Nobody)), false),
                (Mode::Off, a_tasks(TIP), true),
                (Mode::Enforce, own(TIP), false),
                (Mode::Off, by_the_persons_allow(), false),
            ] {
                now.is(mode, &stands);
                let out = send(&route, &way);
                assert_eq!(
                    matches!(out, Outcome::Forward(_)),
                    carried,
                    "{mode:?} {stands:?} {deletes:?} {}: {out:?}",
                    way.what
                );
            }
        }
    }
}

/// S2: a chat that may merge its running task's head gains no write to it. Its push, forced or
/// not, its update of the branch by REST or GraphQL, its rebase and a request opened from it are
/// refused, before a merge, after one, and right after it takes the request out of the queue.
#[test]
fn a_chat_that_may_merge_its_tasks_head_writes_nothing_to_it() {
    purlis_core::unsteered!();
    for deletes in ARMS {
        let route = route(deletes, false, &at(Mode::Log, &a_tasks(TIP)));
        route.advertise("github.com", "acme/app", &["topic"]);
        let writes_are_refused = |when: &str| {
            for (what, method, host, target, body, refusal) in [
                (
                    "push",
                    "POST",
                    "github.com",
                    "/acme/app.git/git-receive-pack",
                    push_body(&[("update", "refs/heads/topic")]),
                    Refusal::NotYourBranch,
                ),
                (
                    "update-branch",
                    "PUT",
                    "api.github.com",
                    "/repos/acme/app/pulls/7/update-branch",
                    format!(r#"{{"expected_head_sha":"{TIP}"}}"#).into_bytes(),
                    Refusal::ProtectedPullHead,
                ),
                (
                    "rebase",
                    "PUT",
                    "gitlab.com",
                    "/api/v4/projects/42/merge_requests/7/rebase",
                    Vec::new(),
                    Refusal::ProtectedPullHead,
                ),
                (
                    "open a request",
                    "POST",
                    "api.github.com",
                    "/repos/acme/app/pulls",
                    br#"{"title":"t","head":"topic","base":"main"}"#.to_vec(),
                    Refusal::UnownedPullHead,
                ),
            ] {
                let out = route.send(method, host, target, &body);
                assert!(
                    matches!(&out, Outcome::Refused(got) if *got == refusal),
                    "{what} {when}: {out:?}"
                );
            }
            for method in ["MERGE", "REBASE"] {
                let out = route.send(
                    "POST",
                    "api.github.com",
                    "/graphql",
                    &graphql(
                        &format!(
                            "mutation{{ updatePullRequestBranch(input:{{pullRequestId:\"PR_7\", expectedHeadOid:\"{TIP}\", updateMethod:{method}}}){{ clientMutationId }} }}"
                        ),
                        serde_json::json!({}),
                    ),
                );
                assert!(
                    !matches!(out, Outcome::Forward(_)),
                    "{method} {when}: {out:?}"
                );
            }
        };
        writes_are_refused("before");
        let enqueue = &ways(TIP)[2];
        assert!(matches!(send(&route, enqueue), Outcome::Forward(_)));
        writes_are_refused("while queued");
        let dequeue = route.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(
                "mutation{ dequeuePullRequest(input:{id:\"PR_7\"}){ clientMutationId } }",
                serde_json::json!({}),
            ),
        );
        assert!(matches!(dequeue, Outcome::Forward(_)), "{dequeue:?}");
        writes_are_refused("right after it left the queue");
    }
}
