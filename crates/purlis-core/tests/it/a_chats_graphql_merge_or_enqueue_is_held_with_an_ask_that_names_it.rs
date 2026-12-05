// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's GraphQL merge or enqueue is held for the person, with an ask that names it**
//! (#7543). Under `guards.merge` = `enforce` the route refuses a `mergePullRequest` or
//! `enqueuePullRequest`; it used to do so with no ask, a dead end. Now it hands the pull request,
//! named by number, **and the act the document names** (merge or enqueue) to the [`HeldSink`],
//! which raises one ask the person's press answers by performing that act and no other, and the
//! chat is told its number. **Nothing is forwarded**: the act happens only on the press.
//! Auto-merge pins the head only when it is turned on, so it is refused with a reason and nobody
//! is asked; so is a GitLab accept that sets a merge strategy. Where the pull request cannot be
//! named, or the document is anything else, nobody is asked and the chat is refused as it was.

use std::sync::{Arc, Mutex};

use purlis_core::enforcement::Mode;
use purlis_core::forge::mergestance::PolicyMergeStance;
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, HeldSink, Kind, Node, ObjectRepo, Outcome, Refusal, Unanswered,
};
use purlis_core::heldact::Requested;
use purlis_core::mergehold::{LandAs, Repo};

use crate::support::forge_proxy::{Auth, Scene, graphql};

/// The asks the sink was handed, and what it tells the chat.
#[derive(Default)]
struct Asked(Mutex<Vec<Requested>>);

struct Sink(Arc<Asked>);

impl HeldSink for Sink {
    fn ask(&self, _: &ChatId, requested: &Requested) -> String {
        let mut asked = self.0.0.lock().unwrap();
        asked.push(requested.clone());
        format!(
            "purlis holds merges. It has asked the person; the merge happens when they approve \
             it in Asks. Ask {}: merge in acme/app.",
            asked.len() + 40
        )
    }
}

/// Which repo, and which pull request number, a node id is.
struct Pulls;

impl ObjectRepo for Pulls {
    fn repo_of(&self, _: Kind, _: &str, id: &str) -> Option<Node> {
        match id {
            "PR_kwDO_1" | "PR_nonumber" | "PR_unanswered" => {
                Some(Node::new("acme/app", "PullRequest"))
            }
            "PR_other" => Some(Node::new("acme/other", "PullRequest")),
            _ => None,
        }
    }

    fn pull_of(
        &self,
        kind: Kind,
        host: &str,
        id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        if id == "PR_unanswered" {
            return Err(Unanswered);
        }
        let path = self.repo_of(kind, host, id).map(|node| node.repo);
        Ok(path.filter(|_| id == "PR_kwDO_1").map(|path| (path, 7)))
    }
}

/// An enforcing scene (the default stance holds every merge) and what its sink was asked.
fn scene() -> (Scene, Arc<Asked>) {
    let asked = Arc::new(Asked::default());
    let sink = Arc::clone(&asked);
    let s = Scene::tuned(Pulls, move |proxy| proxy.with_held(Box::new(Sink(sink))));
    (s, asked)
}

fn mutate(s: &Scene, field: &str, id: &str) -> Outcome {
    // A dequeue names its pull request by `id`; every other merge mutation by `pullRequestId`.
    let key = if field == "dequeuePullRequest" {
        "id"
    } else {
        "pullRequestId"
    };
    let q = format!("mutation{{ {field}(input:{{{key}:\"{id}\"}}){{ clientMutationId }} }}");
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(&q, serde_json::json!({})),
    )
}

fn seven() -> Requested {
    seven_by(LandAs::Merge)
}

fn seven_by(act: LandAs) -> Requested {
    Requested::land_of(Repo::try_from("acme/app".to_owned()).unwrap(), 7, act)
}

#[test]
fn a_merge_raises_one_ask_and_names_it() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = mutate(&s, "mergePullRequest", "PR_kwDO_1");
    let Outcome::Held(held) = &out else {
        panic!("not held, so refused or forwarded: {out:?}");
    };
    assert_eq!(held.refusal, Refusal::Merge);
    assert!(held.said.contains("Ask 41"), "{}", held.said);
    assert_eq!(*asked.0.lock().unwrap(), [seven()], "one ask");
}

/// Each held verb raises one ask that names its own act, so the person's press performs the one
/// the chat asked for: an enqueue is never held as a merge.
#[test]
fn each_verb_raises_one_ask_that_names_its_act() {
    purlis_core::unsteered!();
    for (field, act) in [
        ("mergePullRequest", LandAs::Merge),
        ("enqueuePullRequest", LandAs::Enqueue),
    ] {
        let (s, asked) = scene();
        let out = mutate(&s, field, "PR_kwDO_1");
        let Outcome::Held(held) = &out else {
            panic!("{field}: not held: {out:?}");
        };
        assert_eq!(held.refusal, Refusal::Merge, "{field}");
        assert_eq!(
            *asked.0.lock().unwrap(),
            [seven_by(act)],
            "{field}: one ask"
        );
    }
}

/// The same pull request asked about by a different verb is a different act, never equal to a
/// merge of it.
#[test]
fn an_enqueue_is_not_a_merge() {
    purlis_core::unsteered!();
    assert_ne!(seven_by(LandAs::Enqueue), seven());
}

/// Auto-merge would merge any head pushed after it was turned on, unseen: it is refused with that
/// reason, nobody is asked and nothing is forwarded.
#[test]
fn auto_merge_is_refused_with_a_reason_and_nobody_is_asked() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = mutate(&s, "enablePullRequestAutoMerge", "PR_kwDO_1");
    let Outcome::Held(held) = &out else {
        panic!("not refused with a reason: {out:?}");
    };
    assert_eq!(held.refusal, Refusal::Merge);
    assert!(held.said.contains("any head pushed later"), "{}", held.said);
    assert!(held.said.contains("enqueue"), "{}", held.said);
    assert!(held.said.contains("Nobody was asked"), "{}", held.said);
    assert!(asked.0.lock().unwrap().is_empty(), "nobody was asked");
}

fn accept(s: &Scene, input: &str) -> Outcome {
    let q = format!("mutation{{ mergeRequestAccept(input:{{{input}}}){{ errors }} }}");
    s.send(
        "POST",
        "gitlab.com",
        "/api/graphql",
        &graphql(&q, serde_json::json!({})),
    )
}

/// A GitLab accept with no strategy merges now, which a press does: it is held as a merge.
#[test]
fn a_gitlab_accept_with_no_strategy_is_held_as_a_merge() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = accept(&s, "projectPath:\"group/proj\", iid:\"3\", sha:\"abc\"");
    assert!(matches!(out, Outcome::Held(_)), "{out:?}");
    assert_eq!(
        *asked.0.lock().unwrap(),
        [Requested::land_of(
            Repo::try_from("group/proj".to_owned()).unwrap(),
            3,
            LandAs::Merge
        )]
    );
}

/// `strategy` and `autoMergeStrategy` ask GitLab for a merge when the pipeline succeeds or a
/// train, not a merge now: refused with a reason, and nobody is asked.
#[test]
fn a_gitlab_accept_that_sets_a_strategy_is_refused_with_a_reason_and_nobody_is_asked() {
    purlis_core::unsteered!();
    for set in [
        "strategy:MERGE_WHEN_PIPELINE_SUCCEEDS",
        "autoMergeStrategy:\"merge_train\"",
        "strategy:null",
    ] {
        let (s, asked) = scene();
        let input = format!("projectPath:\"group/proj\", iid:\"3\", {set}");
        let out = accept(&s, &input);
        let Outcome::Held(held) = &out else {
            panic!("{set}: not refused with a reason: {out:?}");
        };
        assert_eq!(held.refusal, Refusal::Merge, "{set}");
        assert!(held.said.contains("merge strategy"), "{set}: {}", held.said);
        assert!(
            held.said.contains("Nobody was asked"),
            "{set}: {}",
            held.said
        );
        assert!(
            asked.0.lock().unwrap().is_empty(),
            "{set}: nobody was asked"
        );
    }
}

#[test]
fn a_held_merge_is_never_forwarded() {
    purlis_core::unsteered!();
    let (s, _) = scene();
    for field in [
        "mergePullRequest",
        "enablePullRequestAutoMerge",
        "enqueuePullRequest",
    ] {
        let out = mutate(&s, field, "PR_kwDO_1");
        assert!(!matches!(out, Outcome::Forward(_)), "{field}: {out:?}");
    }
}

#[test]
fn a_pull_request_the_forge_does_not_number_is_refused_with_its_reason_and_asks_nobody() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = mutate(&s, "mergePullRequest", "PR_nonumber");
    let Outcome::Held(held) = &out else {
        panic!("not answered with a reason: {out:?}");
    };
    assert_eq!(held.refusal, Refusal::Merge);
    assert!(held.said.contains("Nobody was asked"), "{}", held.said);
    assert!(asked.0.lock().unwrap().is_empty());
}

/// A forge that did not answer the number read is not a document purlis could not read (#8685):
/// the chat is told the forge did not answer and to send it again, and nobody is asked.
#[test]
fn a_merge_whose_number_the_forge_did_not_answer_is_told_to_try_again_and_asks_nobody() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = mutate(&s, "mergePullRequest", "PR_unanswered");
    let Outcome::Held(held) = &out else {
        panic!("not answered with a reason: {out:?}");
    };
    assert_eq!(held.refusal, Refusal::Merge);
    assert!(held.said.contains("did not answer"), "{}", held.said);
    assert!(held.said.contains("again"), "{}", held.said);
    assert!(!held.said.contains("could not read"), "{}", held.said);
    assert!(held.said.contains("Nobody was asked"), "{}", held.said);
    assert!(asked.0.lock().unwrap().is_empty());
}

#[test]
fn another_repos_pull_request_an_unknown_one_and_an_undoing_ask_nobody() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    for (field, id) in [
        ("mergePullRequest", "PR_other"),
        ("mergePullRequest", "PR_unknown"),
        ("dequeuePullRequest", "PR_kwDO_1"),
        ("disablePullRequestAutoMerge", "PR_kwDO_1"),
    ] {
        let out = mutate(&s, field, id);
        assert!(
            !matches!(out, Outcome::Held(_) | Outcome::Forward(_)),
            "{field} {id}: {out:?}"
        );
    }
    assert!(asked.0.lock().unwrap().is_empty());
}

#[test]
fn a_request_without_the_chats_sentinel_asks_nobody() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let q = "mutation{ mergePullRequest(input:{pullRequestId:\"PR_kwDO_1\"}){ clientMutationId } }";
    let out = s.send_as(
        &s.a,
        "POST",
        "api.github.com",
        443,
        "/graphql",
        Auth::Bearer("not-the-sentinel"),
        &graphql(q, serde_json::json!({})),
    );
    assert!(matches!(out, Outcome::Refused(_)), "{out:?}");
    assert!(asked.0.lock().unwrap().is_empty());
}

/// The document `gh api graphql -f query=... -f id=... -f head=... -F jump=false` sends (#7678):
/// the pull request's node id, its expected head and `jump` all come in as variables.
const RAW_ENQUEUE: &str = "mutation($id: ID!, $head: GitObjectID!, $jump: Boolean) { \
     enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head, jump: $jump}) { \
     mergeQueueEntry { state position enqueuedAt } } }";

fn raw_enqueue(s: &Scene, id: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            RAW_ENQUEUE,
            serde_json::json!({
                "id": id,
                "head": "6dcb09b5b57875f334f61aebed695e2e4193db5e",
                "jump": false,
            }),
        ),
    )
}

#[test]
fn a_raw_enqueue_with_its_values_as_variables_raises_one_ask_that_names_it() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = raw_enqueue(&s, "PR_kwDO_1");
    let Outcome::Held(held) = &out else {
        panic!("not held, so refused or forwarded: {out:?}");
    };
    assert_eq!(held.refusal, Refusal::Merge);
    assert!(held.said.contains("Ask 41"), "{}", held.said);
    assert_eq!(
        *asked.0.lock().unwrap(),
        [seven_by(LandAs::Enqueue)],
        "one ask"
    );
}

#[test]
fn a_raw_enqueue_of_a_pull_request_the_forge_does_not_number_is_told_why() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = raw_enqueue(&s, "PR_nonumber");
    let Outcome::Held(held) = &out else {
        panic!("not answered with a reason: {out:?}");
    };
    assert_eq!(held.refusal, Refusal::Merge);
    assert!(held.said.contains("Nobody was asked"), "{}", held.said);
    assert!(asked.0.lock().unwrap().is_empty());
}

/// purlis's own enqueue document (`forge/github/queries/enqueue.graphql`) asks the entry's head
/// commit back: a chat that sends it is held the same way.
#[test]
fn an_enqueue_that_asks_back_the_entrys_head_commit_raises_one_ask() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            include_str!("../../src/forge/github/queries/enqueue.graphql"),
            serde_json::json!({
                "id": "PR_kwDO_1",
                "head": "6dcb09b5b57875f334f61aebed695e2e4193db5e",
            }),
        ),
    );
    assert!(matches!(out, Outcome::Held(_)), "not held: {out:?}");
    assert_eq!(*asked.0.lock().unwrap(), [seven_by(LandAs::Enqueue)]);
}

/// The raw enqueue with `jump` declared but left out of `variables` (#7682). A nullable variable
/// with no value and no default is null (GraphQL, "Coercing Variable Values"), so the document is
/// the same enqueue, held with the same ask.
#[test]
fn a_raw_enqueue_that_leaves_out_a_nullable_variable_raises_one_ask_that_names_it() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            RAW_ENQUEUE,
            serde_json::json!({
                "id": "PR_kwDO_1",
                "head": "6dcb09b5b57875f334f61aebed695e2e4193db5e",
            }),
        ),
    );
    let Outcome::Held(held) = &out else {
        panic!("not held, so refused or forwarded: {out:?}");
    };
    assert_eq!(held.refusal, Refusal::Merge);
    assert!(held.said.contains("Ask 41"), "{}", held.said);
    assert_eq!(*asked.0.lock().unwrap(), [seven_by(LandAs::Enqueue)]);
}

/// A non-null variable with no value is an error the forge would answer, not a null: the
/// document is refused and nobody is asked.
#[test]
fn an_enqueue_that_leaves_out_a_non_null_variable_is_refused_and_asks_nobody() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            "mutation($id: ID!, $head: GitObjectID!, $jump: Boolean!) { \
             enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head, jump: $jump}) { \
             mergeQueueEntry { state } } }",
            serde_json::json!({
                "id": "PR_kwDO_1",
                "head": "6dcb09b5b57875f334f61aebed695e2e4193db5e",
            }),
        ),
    );
    assert!(!matches!(out, Outcome::Forward(_)), "{out:?}");
    assert!(asked.0.lock().unwrap().is_empty(), "{out:?}");
}

/// An undeclared variable has no value at all, nullable or not: refused, nobody asked.
#[test]
fn an_enqueue_that_uses_an_undeclared_variable_is_refused_and_asks_nobody() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            "mutation($head: GitObjectID!) { \
             enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head}) { \
             mergeQueueEntry { state } } }",
            serde_json::json!({"head": "6dcb09b5b57875f334f61aebed695e2e4193db5e"}),
        ),
    );
    assert!(!matches!(out, Outcome::Forward(_)), "{out:?}");
    assert!(asked.0.lock().unwrap().is_empty(), "{out:?}");
}

/// Merges held only because this machine has not accepted the project's policy (Broken or
/// Waiting; #8647).
struct Unaccepted;

impl purlis_core::forge::mergestance::MergeStance for Unaccepted {
    fn mode(&self) -> purlis_core::enforcement::Mode {
        purlis_core::enforcement::Mode::Enforce
    }

    fn forwarded(&self, _: &str, _: &str, _: &str) {}

    fn unaccepted(&self) -> bool {
        true
    }
}

/// Where the pull request cannot be named and the merge is held only because the policy is not
/// accepted here, the chat is told so, and that the person accepts it in the window (#8647): it
/// used to hear only that nobody was asked, with nothing for the person to press.
#[test]
fn a_merge_held_by_an_unaccepted_policy_that_cannot_be_named_says_what_the_person_accepts() {
    purlis_core::unsteered!();
    let asked = Arc::new(Asked::default());
    let sink = Arc::clone(&asked);
    let s = Scene::tuned(Pulls, move |proxy| {
        proxy
            .with_held(Box::new(Sink(sink)))
            .with_merge_stance(Arc::new(Unaccepted))
    });
    let out = mutate(&s, "enqueuePullRequest", "PR_nonumber");
    let Outcome::Held(held) = &out else {
        panic!("not answered with a reason: {out:?}");
    };
    assert!(
        held.said.contains("policy isn't accepted on this machine"),
        "{}",
        held.said
    );
    assert!(held.said.contains("purlis's window"), "{}", held.said);
    assert!(asked.0.lock().unwrap().is_empty());
}

/// What `gh pr merge` sends, on a repo with a merge queue as on any other (#8678): the whole
/// input as one `$input` variable. It raises the same Ask, naming the pull request.
#[test]
fn gh_pr_merge_with_its_input_as_one_variable_raises_one_ask_that_names_it() {
    purlis_core::unsteered!();
    let (s, asked) = scene();
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            "mutation PullRequestMerge($input:MergePullRequestInput!){mergePullRequest(input: \
             $input){clientMutationId}}",
            serde_json::json!({
                "input": {
                    "pullRequestId": "PR_kwDO_1",
                    "expectedHeadOid": "6dcb09b5b57875f334f61aebed695e2e4193db5e",
                }
            }),
        ),
    );
    let Outcome::Held(held) = &out else {
        panic!("not held, so refused or forwarded: {out:?}");
    };
    assert!(held.said.contains("Ask 41"), "{}", held.said);
    assert_eq!(*asked.0.lock().unwrap(), [seven()], "one ask");
}

/// What `gh pr merge` sends where the base lands through a merge queue (#8678): auto-merge, its
/// input as one `$input` variable, whatever strategy it was given. Auto-merge is never held or
/// carried (#8766), in `enforce` or `log`, so the chat is told the route that does reach the
/// person: an `enqueuePullRequest` pinned to the head, held as an Ask under `enforce` and carried
/// under `log`. It used to hear only "ask to enqueue it", with no request named.
#[test]
fn gh_pr_merge_on_a_merge_queue_is_refused_naming_the_pinned_enqueue_and_nobody_is_asked() {
    purlis_core::unsteered!();
    for mode in [Mode::Enforce, Mode::Log] {
        let asked = Arc::new(Asked::default());
        let sink = Arc::clone(&asked);
        let s = Scene::tuned(Pulls, move |proxy| {
            proxy
                .with_held(Box::new(Sink(sink)))
                .with_merge_stance(Arc::new(PolicyMergeStance::reading(
                    move || mode,
                    |_, _| {},
                )))
        });
        let out = s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(
                "mutation PullRequestAutoMerge($input:EnablePullRequestAutoMergeInput!)\
                 {enablePullRequestAutoMerge(input: $input){clientMutationId}}",
                serde_json::json!({
                    "input": { "pullRequestId": "PR_kwDO_1", "mergeMethod": "MERGE" }
                }),
            ),
        );
        let Outcome::Held(held) = &out else {
            panic!("{mode:?}: not refused with a reason: {out:?}");
        };
        assert_eq!(held.refusal, Refusal::Merge, "{mode:?}");
        assert!(
            held.said.contains("Nobody was asked"),
            "{mode:?}: {}",
            held.said
        );
        for named in ["enqueuePullRequest", "expectedHeadOid", "gh api graphql"] {
            assert!(
                held.said.contains(named),
                "{mode:?}: the refusal does not name {named}: {}",
                held.said
            );
        }
        assert!(asked.0.lock().unwrap().is_empty(), "{mode:?}: asked");
    }
}

/// [`Pulls`], counting each number read: each is a call to the forge, up to 10 s.
struct CountedPulls(Arc<std::sync::atomic::AtomicUsize>);

impl ObjectRepo for CountedPulls {
    fn repo_of(&self, kind: Kind, host: &str, id: &str) -> Option<Node> {
        Pulls.repo_of(kind, host, id)
    }

    fn pull_of(
        &self,
        kind: Kind,
        host: &str,
        id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Pulls.pull_of(kind, host, id)
    }
}

/// A chat with several repos on one host has the pull request's number read once, not once for
/// each repo until one matches (#8685): the read names the repo, so one read is all there is.
#[test]
fn a_chat_with_many_repos_on_the_host_has_the_number_read_once() {
    purlis_core::unsteered!();
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let asked = Arc::new(Asked::default());
    let sink = Arc::clone(&asked);
    let s = Scene::tuned(CountedPulls(Arc::clone(&reads)), move |proxy| {
        proxy.with_held(Box::new(Sink(sink)))
    });
    let c = ChatId::new("chat-c");
    let sentinel = s.proxy.enrol(
        &c,
        ["acme/one", "acme/two", "acme/app"]
            .into_iter()
            .map(|path| AllowedRepo::new(Kind::GitHub, "github.com", 443, path, "main").unwrap())
            .collect(),
    );
    let q = "mutation{ mergePullRequest(input:{pullRequestId:\"PR_kwDO_1\"}){ clientMutationId } }";
    let out = s.send_as(
        &c,
        "POST",
        "api.github.com",
        443,
        "/graphql",
        Auth::Bearer(sentinel.expose()),
        &graphql(q, serde_json::json!({})),
    );
    assert!(matches!(out, Outcome::Held(_)), "not held: {out:?}");
    assert_eq!(*asked.0.lock().unwrap(), [seven()], "one ask");
    assert_eq!(
        reads.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the number is read once"
    );
}
