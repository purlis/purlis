// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #7848, item 2: a merge that would delete its source branch is not carried unless the chat
//! owns the head.
//!
//! Under `guards.merge` = `log` or `off` the route carries a pinned merge. A forge then deletes
//! the head where it is told to: GitHub's repository setting `delete_branch_on_merge`, GitLab's
//! merge request flags and its merge's `should_remove_source_branch`. A deleted branch ends its
//! owner's record, so a merge of another chat's branch let the merging chat take the name over.
//!
//! Now a carried merge, REST or GraphQL, merge or enqueue, reads the head from the forge first.
//! It is carried only where the chat owns the head by its own push at the forge's tip (never by
//! the person's Allow, whose fast-forward-only marker a delete would drop), or where the forge
//! says it will not delete the head and the merge itself does not ask it to. Anything else falls
//! back to the hold, which asks the person, as `enforce` does: a head the forge cannot read
//! included.

use std::sync::{Arc, Mutex};

use purlis_core::dispatchrecord::{Link, TaskOn};
use purlis_core::enforcement::Mode;
use purlis_core::forge::createdbranches::{
    self, AtMerge, CreatedBranch, NotOwned, OwnedTip, PushedBelow, Standing, Via,
};
use purlis_core::forge::mergestance::{MergeStance, PolicyMergeStance};
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, ChatPolicy, Decision, ForgeRepoId, HeldSink, Kind, MergeHeldBy, Merging,
    Outcome, Refusal, RequestHead, TipSource,
};
use purlis_core::heldact::Requested;

use crate::support::forge_proxy::{
    ObjectsWithHeads, Scene, VOUCHER, graphql, own_and_vouched, push_body,
};

const ID: u64 = 4242;
const PROJECT: &str = "01J0000000000000000000000A";
const TIP: &str = "1111111111111111111111111111111111111111";
/// A whole commit id other than [`TIP`]: a pin to a head the forge does not say now.
const OTHER: &str = "abc1234def5678abc1234def5678abc1234def56";

struct Asks(Arc<Mutex<usize>>);

impl HeldSink for Asks {
    fn ask(&self, _: &ChatId, _: &Requested) -> String {
        *self.0.lock().unwrap() += 1;
        "asked".to_owned()
    }
}

/// How a pull request's head stands for the merging chat.
#[derive(Debug, Clone, Copy)]
enum Head {
    /// The chat's own push, at the forge's tip.
    Mine,
    /// Held by the person's Allow, at the forge's tip.
    Allowed,
    /// Another chat's.
    Theirs,
}

impl Head {
    fn branch(self) -> &'static str {
        match self {
            Self::Mine => "mine",
            Self::Allowed => "allowed",
            Self::Theirs => "theirs",
        }
    }
}

/// chat-a under `mode`, with `Acme/App` (forge id [`ID`]) and GitLab's `group/proj` (forge id
/// 42). Pull request 7 of each (GitHub's node `PR_7`) is from `head`, at [`TIP`], and the forge
/// says it deletes the head once merged where `deletes` is `Some`.
fn scene(mode: Mode, head: Head, deletes: Option<bool>) -> (Scene, Arc<Mutex<usize>>) {
    scene_told(mode, head, deletes, None)
}

/// [`scene`], where the app says `why` of a head the record gives the chat no tip on.
fn scene_told(
    mode: Mode,
    head: Head,
    deletes: Option<bool>,
    why: Option<NotOwned>,
) -> (Scene, Arc<Mutex<usize>>) {
    let mut objects = ObjectsWithHeads::default()
        .pull_at("acme/app", "PR_7", 7, "acme/app", head.branch(), TIP)
        .pull_at("group/proj", "MR_7", 7, "group/proj", head.branch(), TIP);
    if let Some(deletes) = deletes {
        objects = objects.deleting("acme/app", "PR_7", 7, deletes).deleting(
            "group/proj",
            "MR_7",
            7,
            deletes,
        );
    }
    let tips: TipSource = Arc::new(|host, repo_id, branch| {
        let ours =
            (host == "github.com" && repo_id == ID) || (host == "gitlab.com" && repo_id == 42);
        let fast_forward_only = match branch {
            "mine" => false,
            "allowed" => true,
            _ => return None,
        };
        ours.then(|| OwnedTip {
            tip: TIP.to_owned(),
            fast_forward_only,
            given: false,
        })
    });
    // What a merge asks, of the same record.
    let stands = tips.clone();
    let asked = Arc::new(Mutex::new(0));
    let sink = Asks(asked.clone());
    let stance = PolicyMergeStance::reading(move || mode, |_, _| {});
    let s = Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
        proxy
            .with_tips(tips)
            .with_standing(Arc::new(move |head| {
                let standing = stands(head.host, head.repo_id, head.branch)
                    .map_or_else(|| Standing::Not(why.clone()), Standing::Own);
                AtMerge::vouched_by(standing, VOUCHER)
            }))
            .with_held(Box::new(sink))
            .with_merge_stance(Arc::new(stance))
    });
    (s, asked)
}

struct Shape {
    what: &'static str,
    method: &'static str,
    host: &'static str,
    target: &'static str,
    body: Vec<u8>,
}

/// Each merge shape, pinned to `pin`.
fn shapes_pinned(pin: &str) -> Vec<Shape> {
    let gql = |what, host, target, q: String| Shape {
        what,
        method: "POST",
        host,
        target,
        body: graphql(&q, serde_json::json!({})),
    };
    vec![
        Shape {
            what: "github rest merge",
            method: "PUT",
            host: "api.github.com",
            target: "/repos/acme/app/pulls/7/merge",
            body: format!(r#"{{"sha":"{pin}","merge_method":"squash"}}"#).into_bytes(),
        },
        gql(
            "github mergePullRequest",
            "api.github.com",
            "/graphql",
            format!(
                "mutation{{ mergePullRequest(input:{{pullRequestId:\"PR_7\", expectedHeadOid:\"{pin}\"}}){{ clientMutationId }} }}"
            ),
        ),
        gql(
            "github enqueuePullRequest",
            "api.github.com",
            "/graphql",
            format!(
                "mutation{{ enqueuePullRequest(input:{{pullRequestId:\"PR_7\", expectedHeadOid:\"{pin}\"}}){{ clientMutationId }} }}"
            ),
        ),
        Shape {
            what: "gitlab rest merge",
            method: "PUT",
            host: "gitlab.com",
            target: "/api/v4/projects/42/merge_requests/7/merge",
            body: format!(r#"{{"sha":"{pin}"}}"#).into_bytes(),
        },
        gql(
            "gitlab mergeRequestAccept",
            "gitlab.com",
            "/api/graphql",
            format!(
                "mutation{{ mergeRequestAccept(input:{{projectPath:\"group/proj\", iid:\"7\", sha:\"{pin}\"}}){{ errors }} }}"
            ),
        ),
    ]
}

/// Each merge shape, pinned to the head the forge says, [`TIP`].
fn shapes() -> Vec<Shape> {
    shapes_pinned(TIP)
}

fn send(s: &Scene, shape: &Shape) -> Outcome {
    s.send(shape.method, shape.host, shape.target, &shape.body)
}

fn held(out: &Outcome) -> bool {
    matches!(out, Outcome::Held(held) if held.refusal == Refusal::Merge)
}

#[test]
fn a_merge_of_a_head_the_chat_pushed_itself_is_carried_whatever_the_forge_deletes() {
    purlis_core::unsteered!();
    for mode in [Mode::Log, Mode::Off] {
        for deletes in [Some(true), Some(false), None] {
            let (s, _) = scene(mode, Head::Mine, deletes);
            for shape in shapes() {
                let out = send(&s, &shape);
                assert!(
                    matches!(out, Outcome::Forward(_)),
                    "{mode:?} {deletes:?} {}: {out:?}",
                    shape.what
                );
            }
        }
    }
}

#[test]
fn a_merge_that_deletes_a_head_the_chat_does_not_own_falls_back_to_the_hold() {
    purlis_core::unsteered!();
    // What `enforce` answers each shape: the hold, with an ask where the hold names the act.
    let (enforced, asked_under_enforce) = scene(Mode::Enforce, Head::Theirs, Some(true));
    let expected: Vec<Outcome> = shapes()
        .iter()
        .map(|shape| send(&enforced, shape))
        .collect();
    let asks = *asked_under_enforce.lock().unwrap();
    assert!(asks > 0, "enforce asked nothing");
    for mode in [Mode::Log, Mode::Off] {
        // The forge says it deletes the head or keeps it, or does not say.
        for deletes in [Some(true), Some(false), None] {
            for head in [Head::Theirs, Head::Allowed] {
                let (s, asked) = scene(mode, head, deletes);
                for (shape, expected) in shapes().iter().zip(&expected) {
                    let out = send(&s, shape);
                    match (&out, expected) {
                        (Outcome::Held(got), Outcome::Held(want)) => {
                            assert_eq!(got.refusal, want.refusal);
                            // `enforce`'s sentence, then the rule that held it (#9745).
                            assert!(
                                got.said.starts_with(&want.said) && got.said != want.said,
                                "{mode:?} {head:?} {deletes:?} {}: {got:?}",
                                shape.what
                            );
                        }
                        _ => panic!(
                            "{mode:?} {head:?} {deletes:?} {}: {out:?}, under enforce {expected:?}",
                            shape.what
                        ),
                    }
                }
                // Asked of the person exactly as `enforce` asks.
                assert_eq!(*asked.lock().unwrap(), asks, "{mode:?} {head:?}");
            }
        }
    }
}

/// **How a chat stands to a head is asked for a merge alone** (#9745, Q-M10 of #10639), once for
/// each, and a running task's tip carries it only where it is the forge's tip now and the merge is
/// pinned to it. A push to that head, an update-branch, a rebase and a pull request opened from it
/// stay refused, and never ask.
#[test]
fn a_running_tasks_tip_carries_a_merge_pinned_to_it_and_no_other_write_ever_sees_it() {
    purlis_core::unsteered!();
    let with_task_at = |tip: &'static str| {
        let objects = ObjectsWithHeads::default()
            .pull_at("acme/app", "PR_7", 7, "acme/app", "theirs", TIP)
            .pull_at("group/proj", "MR_7", 7, "group/proj", "theirs", TIP);
        let stance = PolicyMergeStance::reading(|| Mode::Log, |_, _| {});
        let asked = Arc::new(Mutex::new(0));
        let asks = asked.clone();
        let s = Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
            proxy
                .with_tips(Arc::new(|_, _, _| None))
                .with_standing(Arc::new(move |head| {
                    *asks.lock().unwrap() += 1;
                    assert_eq!((head.branch, head.sha), ("theirs", TIP));
                    AtMerge::vouched_by(Standing::RunningTask(tip.to_owned()), VOUCHER)
                }))
                .with_held(Box::new(Asks(Arc::default())))
                .with_merge_stance(Arc::new(stance))
        });
        (s, asked)
    };
    for shape in shapes() {
        let (s, asked) = with_task_at(TIP);
        let out = send(&s, &shape);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{}: {out:?}",
            shape.what
        );
        assert_eq!(*asked.lock().unwrap(), 1, "{}", shape.what);
        // Someone pushed after the task: the head is not the one the task left.
        let (s, asked) = with_task_at(OTHER);
        let out = send(&s, &shape);
        assert!(held(&out), "moved since, {}: {out:?}", shape.what);
        assert_eq!(*asked.lock().unwrap(), 1, "held, {}", shape.what);
    }
    for shape in shapes_pinned(OTHER) {
        let out = send(&with_task_at(TIP).0, &shape);
        assert!(held(&out), "pinned elsewhere, {}: {out:?}", shape.what);
    }
    let (s, asked) = with_task_at(TIP);
    s.advertise("github.com", "acme/app", &["theirs"]);
    for (method, host, target, body, refusal) in [
        (
            "PUT",
            "api.github.com",
            "/repos/acme/app/pulls/7/update-branch",
            format!(r#"{{"expected_head_sha":"{TIP}"}}"#).into_bytes(),
            Refusal::ProtectedPullHead,
        ),
        (
            "PUT",
            "gitlab.com",
            "/api/v4/projects/42/merge_requests/7/rebase",
            Vec::new(),
            Refusal::ProtectedPullHead,
        ),
        (
            "POST",
            "api.github.com",
            "/repos/acme/app/pulls",
            br#"{"title":"t","head":"theirs","base":"main"}"#.to_vec(),
            Refusal::UnownedPullHead,
        ),
        (
            "POST",
            "github.com",
            "/acme/app.git/git-receive-pack",
            push_body(&[("update", "refs/heads/theirs")]),
            Refusal::NotYourBranch,
        ),
    ] {
        let out = s.send(method, host, target, &body);
        assert!(
            matches!(&out, Outcome::Refused(got) if *got == refusal),
            "{target}: {out:?}"
        );
    }
    assert_eq!(*asked.lock().unwrap(), 0, "no other write asks");
}

/// **The 403 names the rule that held the merge** (#9745, part 2), so the chat can tell the
/// person why `log` did not carry it. What the app says of the owner only changes the words.
#[test]
fn a_held_merge_says_which_rule_held_it() {
    purlis_core::unsteered!();
    const RULE: &str = "Held whatever `guards.merge` says";
    let own = "this chat does not own the head at the forge's tip";
    for (head, pin, why, says) in [
        (Head::Theirs, TIP, None, own),
        (Head::Theirs, TIP, Some(NotOwned::Nobody), "has no record"),
        (
            Head::Theirs,
            TIP,
            Some(NotOwned::DoesNotCount),
            "no chat in this lineage owns the head of request 7",
        ),
        (
            Head::Theirs,
            TIP,
            Some(NotOwned::MovedSince),
            "the branch moved since",
        ),
        (Head::Allowed, TIP, None, "the person's Allow"),
        (Head::Mine, OTHER, None, "names another commit"),
    ] {
        for shape in shapes_pinned(pin) {
            let (s, _) = scene_told(Mode::Log, head, Some(true), why.clone());
            let out = send(&s, &shape);
            assert!(held(&out), "{head:?} {why:?} {}: {out:?}", shape.what);
            let Outcome::Held(told) = out else { continue };
            assert!(
                told.said.contains(RULE) && told.said.contains(says),
                "{head:?} {why:?} {}: {told:?}",
                shape.what
            );
            // Under `enforce` the rule is `guards.merge` itself, and nothing is added.
            let (s, _) = scene_told(Mode::Enforce, head, Some(true), why.clone());
            let out = send(&s, &shape);
            assert!(
                matches!(&out, Outcome::Held(told) if !told.said.contains(RULE)),
                "{}: {out:?}",
                shape.what
            );
        }
    }
}

/// #10647: what the decision came to is said beside it, and agrees with it: carried with the
/// request and the pinned head, held by its rule, refused with the words the chat is told, or no
/// merge at all.
#[test]
fn the_decision_on_a_merge_says_what_it_came_to() {
    purlis_core::unsteered!();
    let decide = |own: bool, vouched: bool, query: &str| {
        let objects = ObjectsWithHeads::default()
            .pull_at("acme/app", "PR_7", 7, "acme/app", "theirs", TIP)
            .deleting("acme/app", "PR_7", 7, false);
        let mut repo =
            AllowedRepo::new(Kind::GitHub, "github.com", 443, "Acme/App", "main").unwrap();
        if own {
            repo = repo.with_own_branches(&[("theirs", TIP)]);
        }
        let mut policy = ChatPolicy::new(vec![repo.with_forge_id(ForgeRepoId::for_a_test(ID))]);
        if vouched {
            policy = policy.with_standing(Arc::new(own_and_vouched(TIP)));
        }
        policy.decide_merging(
            &RequestHead::new("POST", "api.github.com", 443, "/graphql")
                .with_content_type(Some("application/json")),
            &graphql(query, serde_json::json!({})),
            &objects,
        )
    };
    let merge = |pin: &str| {
        format!(
            "mutation{{ mergePullRequest(input:{{pullRequestId:\"PR_7\"{pin}}}){{ clientMutationId }} }}"
        )
    };
    let pinned = merge(&format!(", expectedHeadOid:\"{}\"", TIP.to_uppercase()));
    let (decision, merging) = decide(true, true, &pinned);
    assert!(matches!(decision, Decision::Allow(_)), "{decision:?}");
    assert_eq!(
        merging,
        Merging::Carried {
            request: 7,
            head: TIP.to_owned(),
            voucher: VOUCHER.to_owned(),
            pushed_by: None,
            base: "main".to_owned(),
            queues: false,
        }
    );
    // The same merge, with nothing that says a vouch counts: refused, and never carried.
    let (decision, merging) = decide(true, false, &pinned);
    assert_eq!(decision, Decision::Refuse(Refusal::Merge));
    assert!(
        matches!(&merging, Merging::Refused(said) if said.contains("has no ready vouch")),
        "{merging:?}"
    );
    let refused = Decision::Refuse(Refusal::Merge);
    let not_owned = MergeHeldBy::NotOwned {
        why: None,
        request: 7,
    };
    assert_eq!(
        decide(false, false, &pinned),
        (refused.clone(), Merging::Held(not_owned))
    );
    let (decision, merging) = decide(false, false, &merge(""));
    assert_eq!(decision, refused);
    assert!(
        matches!(&merging, Merging::Refused(said) if said.contains("Nobody was asked")
            && said.contains("must pin the head")),
        "{merging:?}"
    );
    let (decision, merging) = decide(
        false,
        false,
        "mutation{ dequeuePullRequest(input:{id:\"PR_7\"}){ clientMutationId } }",
    );
    assert!(matches!(decision, Decision::Allow(_)), "{decision:?}");
    assert_eq!(merging, Merging::NotAMerge);
}

/// Keeps what it is told of each merge forwarded.
struct Told(Arc<Mutex<Vec<Merging>>>);

impl MergeStance for Told {
    fn mode(&self) -> Mode {
        Mode::Log
    }

    fn forwarded(&self, _: &str, _: &str, _: &str, merging: &Merging) -> Result<(), MergeHeldBy> {
        self.0.lock().unwrap().push(merging.clone());
        Ok(())
    }
}

/// #10647: a merge that is sent is told of with its request and head; one refused for its shape
/// is told to the chat alone, and nobody is asked.
#[test]
fn a_sent_merge_is_told_of_by_its_request_and_head_and_a_refused_one_asks_nobody() {
    purlis_core::unsteered!();
    let objects = ObjectsWithHeads::default()
        .pull_at("acme/app", "PR_7", 7, "acme/app", "theirs", TIP)
        .deleting("acme/app", "PR_7", 7, false)
        .pull_at("group/proj", "MR_7", 7, "group/proj", "theirs", TIP)
        .deleting("group/proj", "MR_7", 7, false);
    let (sent, asked) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(0)));
    let (stance, sink) = (Told(sent.clone()), Asks(asked.clone()));
    let s = Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
        proxy
            .with_standing(Arc::new(|_| {
                AtMerge::vouched_by(Standing::RunningTask(TIP.to_owned()), VOUCHER)
            }))
            .with_held(Box::new(sink))
            .with_merge_stance(Arc::new(stance))
    });
    for shape in shapes() {
        let out = send(&s, &shape);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{}: {out:?}",
            shape.what
        );
        assert_eq!(
            std::mem::take(&mut *sent.lock().unwrap()),
            [Merging::Carried {
                request: 7,
                head: TIP.to_owned(),
                voucher: VOUCHER.to_owned(),
                pushed_by: None,
                base: "main".to_owned(),
                queues: shape.what == "github enqueuePullRequest",
            }],
            "{}",
            shape.what
        );
    }
    for shape in shapes_pinned("") {
        let out = send(&s, &shape);
        let refused = held(&out) || matches!(out, Outcome::Refused(Refusal::Merge));
        assert!(refused, "{}: {out:?}", shape.what);
        assert_eq!(*asked.lock().unwrap(), 0, "{} asked", shape.what);
    }
    assert!(sent.lock().unwrap().is_empty());
}

/// What the chat is told of each merge shape held for `head` and `why`.
fn told(head: Head, why: Option<NotOwned>) -> Vec<(&'static str, String)> {
    shapes()
        .iter()
        .map(|shape| {
            let (s, _) = scene_told(Mode::Log, head, Some(true), why.clone());
            match send(&s, shape) {
                Outcome::Held(told) => (shape.what, told.said),
                out => panic!("{head:?} {why:?} {}: {out:?}", shape.what),
            }
        })
        .collect()
}

/// #10647: a head recorded for a chat this one is not above is said by its request, whichever
/// way the merge named it.
#[test]
fn a_merge_held_for_anothers_head_names_the_request_in_one_sentence() {
    purlis_core::unsteered!();
    for (shape, said) in told(Head::Theirs, Some(NotOwned::DoesNotCount)) {
        assert!(
            said.ends_with(
                " Held whatever `guards.merge` says: no chat in this lineage owns the head of \
                 request 7."
            ),
            "{shape}: {said}"
        );
    }
}

/// #10647: only a rule about deleting the head speaks of it. Whose the head is holds a merge for
/// its own reason.
#[test]
fn a_held_merge_speaks_of_deleting_the_head_only_where_that_is_why_it_is_held() {
    purlis_core::unsteered!();
    for (head, why, about_deletion) in [
        (Head::Allowed, None, true),
        (Head::Theirs, None, false),
        (Head::Theirs, Some(NotOwned::Nobody), false),
        (Head::Theirs, Some(NotOwned::DoesNotCount), false),
        (Head::Theirs, Some(NotOwned::MovedSince), false),
    ] {
        for (shape, said) in told(head, why.clone()) {
            assert_eq!(
                said.contains("the forge may delete the head once merged"),
                about_deletion,
                "{head:?} {why:?} {shape}: {said}"
            );
        }
    }
}

#[test]
fn a_merge_that_keeps_a_head_the_chat_does_not_own_is_held_as_one_that_deletes_it_is() {
    purlis_core::unsteered!();
    for head in [Head::Theirs, Head::Allowed] {
        let (s, _) = scene(Mode::Off, head, Some(false));
        for shape in shapes() {
            let out = send(&s, &shape);
            assert!(held(&out), "{head:?} {}: {out:?}", shape.what);
        }
    }
}

/// A GitLab merge that itself asks to delete the source branch deletes it whatever the merge
/// request says, so it is carried only on a head the chat pushed itself.
#[test]
fn a_gitlab_merge_that_asks_to_delete_the_head_is_carried_only_on_the_chats_own() {
    purlis_core::unsteered!();
    let rest = |s: &Scene| {
        s.send(
            "PUT",
            "gitlab.com",
            "/api/v4/projects/42/merge_requests/7/merge",
            format!(r#"{{"sha":"{TIP}","should_remove_source_branch":true}}"#).as_bytes(),
        )
    };
    let gql = |s: &Scene| {
        s.send(
            "POST",
            "gitlab.com",
            "/api/graphql",
            &graphql(
                &format!(
                    "mutation{{ mergeRequestAccept(input:{{projectPath:\"group/proj\", iid:\"7\", sha:\"{TIP}\", shouldRemoveSourceBranch: true}}){{ errors }} }}"
                ),
                serde_json::json!({}),
            ),
        )
    };
    let (s, _) = scene(Mode::Off, Head::Theirs, Some(false));
    let out = rest(&s);
    assert!(held(&out), "rest: {out:?}");
    let out = gql(&s);
    assert!(held(&out), "graphql: {out:?}");

    let (s, _) = scene(Mode::Off, Head::Mine, Some(false));
    let out = rest(&s);
    assert!(matches!(out, Outcome::Forward(_)), "rest, mine: {out:?}");
    let out = gql(&s);
    assert!(matches!(out, Outcome::Forward(_)), "graphql, mine: {out:?}");
}

/// The head the record holds must be the forge's: a head another push moved since the chat
/// pushed it is not the chat's to delete.
#[test]
fn a_merge_of_the_chats_branch_moved_since_its_push_falls_back_to_the_hold() {
    purlis_core::unsteered!();
    let objects = ObjectsWithHeads::default()
        .pull_at("acme/app", "PR_7", 7, "acme/app", "mine", &"3".repeat(40))
        .deleting("acme/app", "PR_7", 7, true);
    let tips: TipSource = Arc::new(|_, _, branch| {
        (branch == "mine").then(|| OwnedTip {
            tip: TIP.to_owned(),
            fast_forward_only: false,
            given: false,
        })
    });
    let stance = PolicyMergeStance::reading(|| Mode::Off, |_, _| {});
    let asked = Arc::new(Mutex::new(0));
    let sink = Asks(asked.clone());
    let s = Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
        proxy
            .with_tips(tips)
            .with_held(Box::new(sink))
            .with_merge_stance(Arc::new(stance))
    });
    // Pinned to the tip the chat pushed, and to the head someone else put there since.
    for (pin, says) in [
        (TIP.to_owned(), "names another commit"),
        ("3".repeat(40), "the branch moved since"),
    ] {
        let out = send(&s, &shapes_pinned(&pin)[0]);
        assert!(
            matches!(&out, Outcome::Held(told) if told.said.contains(says)),
            "{pin}: {out:?}"
        );
    }
}

/// The pin must be the head just read (#7848, round 2): a merge pinned to another commit would
/// have the forge merge, and delete, a head pushed after the read, which the record never saw.
#[test]
fn a_merge_of_the_chats_own_head_pinned_to_another_commit_falls_back_to_the_hold() {
    purlis_core::unsteered!();
    for mode in [Mode::Log, Mode::Off] {
        for deletes in [Some(true), None] {
            let (s, _) = scene(mode, Head::Mine, deletes);
            for shape in shapes_pinned(OTHER) {
                let out = send(&s, &shape);
                assert!(held(&out), "{mode:?} {deletes:?} {}: {out:?}", shape.what);
            }
        }
    }
}

/// How the merging chat stands to a head it may merge, by the app's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pushed {
    /// It pushed the head itself.
    Itself,
    /// A task below it did, running now.
    RunningBelow,
    /// A task below it did, and has ended.
    EndedBelow,
}

/// What the app answers of a vouched head at [`TIP`] that `by` pushed.
fn vouched_head(by: Pushed, owner: Option<&str>) -> AtMerge {
    let own = Standing::Own(OwnedTip {
        tip: TIP.to_owned(),
        fast_forward_only: false,
        given: false,
    });
    let below = Some(PushedBelow {
        owner: owner.map(str::to_owned),
    });
    match by {
        Pushed::Itself => AtMerge::vouched_by(own, VOUCHER),
        Pushed::RunningBelow => AtMerge {
            below,
            ..AtMerge::vouched_by(Standing::RunningTask(TIP.to_owned()), VOUCHER)
        },
        Pushed::EndedBelow => AtMerge {
            below,
            ..AtMerge::vouched_by(own, VOUCHER)
        },
    }
}

/// Request 7 of each forge, which stands so for the merging chat, on a forge that `deletes` the head
/// once merged or keeps it.
fn standing_scene(mode: Mode, at: AtMerge, deletes: bool) -> (Scene, Arc<Mutex<usize>>) {
    let objects = ObjectsWithHeads::default()
        .pull_at("acme/app", "PR_7", 7, "acme/app", "theirs", TIP)
        .deleting("acme/app", "PR_7", 7, deletes)
        .pull_at("group/proj", "MR_7", 7, "group/proj", "theirs", TIP)
        .deleting("group/proj", "MR_7", 7, deletes);
    let asked = Arc::new(Mutex::new(0));
    let sink = Asks(asked.clone());
    let stance = PolicyMergeStance::reading(move || mode, |_, _| {});
    let s = Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
        proxy
            .with_standing(Arc::new(move |_| at.clone()))
            .with_held(Box::new(sink))
            .with_merge_stance(Arc::new(stance))
    });
    (s, asked)
}

/// GitLab's two merges of request 7, `asking` as REST's JSON and as GraphQL's input say it.
fn gitlab_merges(rest: &str, graphql_input: &str) -> [(&'static str, &'static str, Vec<u8>); 2] {
    [
        (
            "PUT",
            "/api/v4/projects/42/merge_requests/7/merge",
            format!(r#"{{"sha":"{TIP}"{rest}}}"#).into_bytes(),
        ),
        (
            "POST",
            "/api/graphql",
            graphql(
                &format!(
                    "mutation{{ mergeRequestAccept(input:{{projectPath:\"group/proj\", iid:\"7\", \
                     sha:\"{TIP}\"{graphql_input}}}){{ errors }} }}"
                ),
                serde_json::json!({}),
            ),
        ),
    ]
}

/// #10668 (R-049): no merge that goes without the person takes the front of the queue, the chat's
/// own head included. It is refused, whoever pushed the head, and nobody is asked.
#[test]
fn an_enqueue_that_jumps_the_queue_is_refused_and_nobody_is_asked() {
    purlis_core::unsteered!();
    let enqueue = |s: &Scene, jump: &str| {
        s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(
                &format!(
                    "mutation{{ enqueuePullRequest(input:{{pullRequestId:\"PR_7\", \
                     expectedHeadOid:\"{TIP}\"{jump}}}){{ clientMutationId }} }}"
                ),
                serde_json::json!({}),
            ),
        )
    };
    let mut heads: Vec<AtMerge> = [Pushed::Itself, Pushed::RunningBelow, Pushed::EndedBelow]
        .map(|by| vouched_head(by, None))
        .into();
    // Its shape is read before whose the head is.
    heads.push(AtMerge::unvouched(Standing::Not(None)));
    for mode in [Mode::Log, Mode::Off] {
        for at in &heads {
            let (s, asked) = standing_scene(mode, at.clone(), false);
            let out = enqueue(&s, ", jump: true");
            assert!(
                matches!(&out, Outcome::Held(told) if told.refusal == Refusal::Merge && told.said
                    == "Refused: a merge purlis carries without the person can't jump the queue. \
                        Send it again without `jump`."),
                "{mode:?} {at:?}: {out:?}"
            );
            assert_eq!(*asked.lock().unwrap(), 0, "{mode:?} {at:?}");
        }
        for jump in ["", ", jump: false", ", jump: null"] {
            let (s, _) = standing_scene(mode, vouched_head(Pushed::Itself, None), false);
            let out = enqueue(&s, jump);
            assert!(
                matches!(out, Outcome::Forward(_)),
                "{mode:?} {jump}: {out:?}"
            );
        }
    }
}

/// #10668 (R-049): GitLab's form of the jump. A merge that sets `skip_merge_train` goes past a merge
/// train, so none is carried, the chat's own head included, however the flag is written.
#[test]
fn a_gitlab_merge_that_skips_the_merge_train_is_refused_and_nobody_is_asked() {
    purlis_core::unsteered!();
    let merge = |at: AtMerge, body: &str| {
        let (s, asked) = standing_scene(Mode::Log, at, false);
        let out = s.send(
            "PUT",
            "gitlab.com",
            "/api/v4/projects/42/merge_requests/7/merge",
            body.as_bytes(),
        );
        let asked = *asked.lock().unwrap();
        (out, asked)
    };
    let json = |rest: &str| format!(r#"{{"sha":"{TIP}"{rest}}}"#);
    let form = |rest: &str| format!("sha={TIP}{rest}");
    for by in [Pushed::Itself, Pushed::RunningBelow, Pushed::EndedBelow] {
        for body in [
            json(r#","skip_merge_train":true"#),
            json(r#","skip_merge_train":"true""#),
            json(r#","skip_merge_train":1"#),
            json(r#","Skip_Merge_Train":true"#),
            form("&skip_merge_train=true"),
            form("&skip_merge_train=1"),
            form("&skip_merge_train=false&skip_merge_train=true"),
        ] {
            let (out, asked) = merge(vouched_head(by, None), &body);
            assert!(
                matches!(&out, Outcome::Held(told) if told.refusal == Refusal::Merge && told.said
                    == "Refused: a merge purlis carries without the person can't jump the queue. \
                        Send it again without `skip_merge_train`."),
                "{by:?} {body}: {out:?}"
            );
            assert_eq!(asked, 0, "{by:?} {body}");
        }
        for body in [
            json(""),
            json(r#","skip_merge_train":false"#),
            json(r#","skip_merge_train":null"#),
            form(""),
            form("&skip_merge_train=false"),
        ] {
            let (out, _) = merge(vouched_head(by, None), &body);
            assert!(matches!(out, Outcome::Forward(_)), "{by:?} {body}: {out:?}");
        }
    }
}

/// #10668 (R-050, R-189): a merge asks GitLab to delete the source branch only where the merging
/// chat pushed that branch. One by a chat above is refused, named, with nobody asked, the head of a
/// task that has ended included.
#[test]
fn a_chat_above_does_not_ask_gitlab_to_delete_the_branch_it_merges() {
    purlis_core::unsteered!();
    let asking = [
        gitlab_merges(
            r#","should_remove_source_branch":true"#,
            ", shouldRemoveSourceBranch: true",
        ),
        gitlab_merges(
            r#","remove_source_branch":"true""#,
            ", removeSourceBranch: true",
        ),
        gitlab_merges(
            r#","force_remove_source_branch":1"#,
            ", forceRemoveSourceBranch: true",
        ),
    ];
    for mode in [Mode::Log, Mode::Off] {
        for (by, owner, whose) in [
            (Pushed::RunningBelow, Some("the builder"), "`the builder`"),
            (Pushed::EndedBelow, Some("the builder"), "`the builder`"),
            (Pushed::RunningBelow, None, "another chat"),
        ] {
            for (method, target, body) in asking.iter().flatten() {
                let (s, asked) = standing_scene(mode, vouched_head(by, owner), false);
                let out = s.send(method, "gitlab.com", target, body);
                let said = format!(
                    "Refused: a merge purlis carries without the person can't delete {whose}'s \
                     branch. Send it again without asking to delete the source branch."
                );
                assert!(
                    matches!(&out, Outcome::Held(told)
                        if told.refusal == Refusal::Merge && told.said == said),
                    "{mode:?} {by:?} {target}: {out:?}"
                );
                assert_eq!(*asked.lock().unwrap(), 0, "{mode:?} {by:?} {target}");
            }
        }
        for (method, target, body) in asking.iter().flatten() {
            let (s, _) = standing_scene(mode, vouched_head(Pushed::Itself, None), false);
            let out = s.send(method, "gitlab.com", target, body);
            assert!(
                matches!(out, Outcome::Forward(_)),
                "its own, {mode:?} {target}: {out:?}"
            );
        }
    }
}

/// #10668: what the merge itself asks is all that is read. A request GitLab already deletes the
/// source branch of is carried for a chat above, and so is a merge that says not to delete it.
#[test]
fn a_chat_above_merges_where_the_request_and_not_the_merge_deletes_the_branch() {
    purlis_core::unsteered!();
    for by in [Pushed::RunningBelow, Pushed::EndedBelow] {
        for deletes in [true, false] {
            for (rest, input) in [
                ("", ""),
                (
                    r#","should_remove_source_branch":false"#,
                    ", shouldRemoveSourceBranch: false",
                ),
            ] {
                for (method, target, body) in gitlab_merges(rest, input) {
                    let (s, _) = standing_scene(Mode::Log, vouched_head(by, None), deletes);
                    let out = s.send(method, "gitlab.com", target, &body);
                    assert!(
                        matches!(out, Outcome::Forward(_)),
                        "{by:?} {deletes} {rest} {target}: {out:?}"
                    );
                }
            }
        }
    }
}

/// R-241: a merge only the key holds is said to want nothing else. One on GitLab is not, as whether
/// its project has a merge train is not read of a merge that is held anyway (#11202).
#[test]
fn a_merge_only_the_key_holds_is_said_so_on_github_alone() {
    purlis_core::unsteered!();
    for (what, repo, target, alone) in [
        (
            "github",
            AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main"),
            "/repos/acme/app/pulls/7/merge",
            true,
        ),
        (
            "gitlab",
            AllowedRepo::new(Kind::GitLab, "gitlab.com", 443, "group/proj", "main"),
            "/api/v4/projects/group%2Fproj/merge_requests/7/merge",
            false,
        ),
    ] {
        let objects = ObjectsWithHeads::default()
            .pull_at("acme/app", "PR_7", 7, "acme/app", "theirs", TIP)
            .deleting("acme/app", "PR_7", 7, false)
            .pull_at("group/proj", "MR_7", 7, "group/proj", "theirs", TIP)
            .deleting("group/proj", "MR_7", 7, false);
        let repo = repo.unwrap().with_forge_id(ForgeRepoId::for_a_test(42));
        let two_steps = Standing::Not(Some(NotOwned::MoreThanOneStep {
            owner: None,
            the_key_alone: true,
        }));
        let policy = ChatPolicy::new(vec![repo]).with_standing(Arc::new(move |_| {
            AtMerge::vouched_by(two_steps.clone(), VOUCHER)
        }));
        let host = if what == "github" {
            "api.github.com"
        } else {
            "gitlab.com"
        };
        let (_, merging) = policy.decide_merging(
            &RequestHead::new("PUT", host, 443, target).with_content_type(Some("application/json")),
            format!(r#"{{"sha":"{TIP}"}}"#).as_bytes(),
            &objects,
        );
        assert!(
            matches!(&merging, Merging::Held(why) if why.is_the_key_alone() == alone),
            "{what}: {merging:?}"
        );
    }
}

/// #10668 (R-190): an edit that sets the source branch's delete on a request whose head a task below
/// pushed is refused as it was, though the same chat may merge it.
#[test]
fn a_chat_above_does_not_edit_its_tasks_request_to_delete_the_branch() {
    purlis_core::unsteered!();
    let (s, asked) = standing_scene(
        Mode::Log,
        vouched_head(Pushed::RunningBelow, Some("the builder")),
        false,
    );
    for (method, target, body) in [
        (
            "PUT",
            "/api/v4/projects/42/merge_requests/7",
            br#"{"remove_source_branch":true}"#.to_vec(),
        ),
        (
            "POST",
            "/api/graphql",
            graphql(
                "mutation{ mergeRequestUpdate(input:{projectPath:\"group/proj\", iid:\"7\", \
                 removeSourceBranch: true}){ errors } }",
                serde_json::json!({}),
            ),
        ),
    ] {
        let out = s.send(method, "gitlab.com", target, &body);
        assert!(
            matches!(out, Outcome::Refused(Refusal::UnownedPullHead)),
            "{target}: {out:?}"
        );
    }
    assert_eq!(*asked.lock().unwrap(), 0);
}

/// #10670 (R-190): the same of a task that has ended, whose branch the chat above may push. Its own
/// request it may still set to delete the branch, opening it or editing it.
#[test]
fn a_chat_above_does_not_set_an_ended_tasks_branch_to_be_deleted() {
    purlis_core::unsteered!();
    for (by, may) in [(Pushed::EndedBelow, false), (Pushed::Itself, true)] {
        let at = vouched_head(by, Some("the builder"));
        let objects = ObjectsWithHeads::default()
            .pull_at("group/proj", "MR_7", 7, "group/proj", "theirs", TIP)
            .branch_at("group/proj", "theirs", TIP);
        // What a push reads of either: the branch is the chat's to move from this tip.
        let tips: TipSource = Arc::new(|_, _, branch| {
            (branch == "theirs").then(|| OwnedTip {
                tip: TIP.to_owned(),
                fast_forward_only: false,
                given: false,
            })
        });
        let s = Scene::with_github_ids(objects, &[], false, &[], move |proxy| {
            proxy
                .with_tips(tips)
                .with_standing(Arc::new(move |_| at.clone()))
        });
        let opens = "/api/v4/projects/42/merge_requests";
        let opened = r#""title":"t","source_branch":"theirs","target_branch":"main""#;
        for (what, method, target, body) in [
            (
                "edit",
                "PUT",
                "/api/v4/projects/42/merge_requests/7",
                r#"{"remove_source_branch":true}"#.to_owned(),
            ),
            (
                "open",
                "POST",
                opens,
                format!(r#"{{{opened},"remove_source_branch":true}}"#),
            ),
        ] {
            let out = s.send(method, "gitlab.com", target, body.as_bytes());
            if may {
                assert!(matches!(out, Outcome::Forward(_)), "{by:?} {what}: {out:?}");
            } else {
                assert!(
                    matches!(out, Outcome::Refused(Refusal::UnownedPullHead)),
                    "{by:?} {what}: {out:?}"
                );
            }
        }
        // To open it with the branch kept is its to do either way.
        let kept = format!("{{{opened}}}");
        let out = s.send("POST", "gitlab.com", opens, kept.as_bytes());
        assert!(matches!(out, Outcome::Forward(_)), "{by:?}: {out:?}");
    }
}

/// #11202: a chat above whose push record gives it an ended task's branch, but whose standing to that
/// head is not known, does not set the branch to be deleted: the record holds a line that does not
/// read, or a dispatch on the way to the task does not. Its own branch it may, while its record reads.
#[test]
fn a_head_the_record_cannot_place_is_not_set_to_be_deleted() {
    purlis_core::unsteered!();
    let ended = Link::Task(TaskOn::Ended);
    let unread = Link::Unread { name: None };
    for (what, pusher, link, damaged, may) in [
        ("its own", "above", ended.clone(), false, true),
        (
            "its own, a line unread",
            "above",
            ended.clone(),
            true,
            false,
        ),
        ("its ended task's", "task", ended.clone(), false, false),
        ("a line unread", "task", ended, true, false),
        ("a dispatch unread", "task", unread, false, false),
    ] {
        let config = tempfile::tempdir().expect("a config folder");
        let root = config.path().to_owned();
        let made = CreatedBranch {
            host: "gitlab.com".to_owned(),
            repo: "group/proj".to_owned(),
            repo_id: Some(42),
            branch: "theirs".to_owned(),
            tip: TIP.to_owned(),
            fast_forward_only: false,
        };
        createdbranches::record_via(&root, PROJECT, pusher, &[made], Some(Via::Route))
            .expect("recorded");
        if damaged {
            let mut record = std::fs::OpenOptions::new()
                .append(true)
                .open(createdbranches::file_in(&root))
                .expect("the record");
            std::io::Write::write_all(&mut record, b"{\"host\n").expect("a line cut short");
        }
        let (tips, stands) = (root.clone(), root);
        let s = Scene::with_github_ids(
            ObjectsWithHeads::default()
                .pull_at("group/proj", "MR_7", 7, "group/proj", "theirs", TIP)
                .branch_at("group/proj", "theirs", TIP),
            &[],
            false,
            &[],
            move |proxy| {
                proxy
                    .with_tips(Arc::new(move |host, id, branch| {
                        createdbranches::owned_tip_for(
                            &tips,
                            PROJECT,
                            "above",
                            host,
                            id,
                            branch,
                            &|_| true,
                        )
                    }))
                    .with_standing(Arc::new(move |head| {
                        let link = |_: &createdbranches::Owner| link.clone();
                        let standing = createdbranches::merge_standing(
                            &stands,
                            Some(PROJECT),
                            "above",
                            head,
                            &link,
                        );
                        // As the app reads it: told only of a head the chat may merge.
                        let below = (!matches!(standing, Standing::Not(_)))
                            .then(|| {
                                createdbranches::Pushes::read(&stands).pushed_below(
                                    "above",
                                    head,
                                    &|_| None,
                                )
                            })
                            .flatten();
                        AtMerge {
                            below,
                            ..AtMerge::unvouched(standing)
                        }
                    }))
            },
        );
        let edit = |body: &str| {
            let request = "/api/v4/projects/42/merge_requests/7";
            s.send("PUT", "gitlab.com", request, body.as_bytes())
        };
        let out = edit(r#"{"remove_source_branch":true}"#);
        if may {
            assert!(matches!(out, Outcome::Forward(_)), "{what}: {out:?}");
        } else {
            assert!(
                matches!(out, Outcome::Refused(Refusal::UnownedPullHead)),
                "{what}: {out:?}"
            );
        }
        let out = edit(r#"{"title":"t"}"#);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{what}, no delete: {out:?}"
        );
    }
}
