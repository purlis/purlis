// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10670: **a branch is not moved from the head of a request in a merge queue** (R-053, R-055). The
//! route asks the app's list of queued requests ([`QueuedHeads`]) before it carries a push, an
//! update-branch or a rebase, and refuses one that starts from a listed head. Where the list does
//! not read, a push to a branch with an open request is refused, naming the file.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use purlis_core::forge::proxy::{
    CiObject, CiRef, HeadWaits, Kind, Node, ObjectRepo, OnItsWay, Outcome, PullHead, PullRef,
    QueuedHeads, Refusal, RequestHead,
};
use serde_json::json;

use crate::support::forge_proxy::{
    Auth, ObjectsWithHeads, Scene, graphql, headers, is_refused, push_body,
};

/// The tip chat-a left on its branches, which [`push_body`]'s updates start from.
const TIP: &str = "1111111111111111111111111111111111111111";
const LIST: &str = "/data/merge-queued/0a1b.json";
const ID: u64 = 4242;

/// The app's list of queued requests: what waits on [`TIP`], and what the route asked of it.
struct Listed {
    waits: Option<HeadWaits>,
    asked: Mutex<Vec<(String, u16, String, String)>>,
    /// The commits said to be on their way, each alive until its write is answered.
    moving: Mutex<Vec<(String, Weak<()>)>>,
}

impl Listed {
    /// The commits on their way now.
    fn on_their_way(&self) -> Vec<String> {
        let mut moving = self.moving.lock().unwrap();
        moving.retain(|(_, held)| held.strong_count() > 0);
        moving.iter().map(|(oid, _)| oid.clone()).collect()
    }
}

impl QueuedHeads for Listed {
    fn waits_on_head(&self, host: &str, port: u16, repo: &str, oid: &str) -> Option<HeadWaits> {
        let on_their_way = self.on_their_way();
        assert!(
            on_their_way.contains(&oid.to_owned()),
            "said before the list is asked"
        );
        let asked = (host.to_owned(), port, repo.to_owned(), oid.to_owned());
        self.asked.lock().unwrap().push(asked);
        self.waits
            .filter(|waits| *waits == HeadWaits::ListUnread || oid == TIP)
    }

    fn on_its_way(&self, _: &str, _: u16, _: &str, oid: &str) -> OnItsWay {
        let held = Arc::new(());
        let one = (oid.to_owned(), Arc::downgrade(&held));
        self.moving.lock().unwrap().push(one);
        OnItsWay::holding(held)
    }

    fn list(&self) -> Option<PathBuf> {
        Some(PathBuf::from(LIST))
    }
}

/// The forge, which says `open` of whether a request is open from a branch.
struct Forge {
    objects: ObjectsWithHeads,
    open: Option<bool>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl ObjectRepo for Forge {
    fn repo_of(&self, kind: Kind, host: &str, port: u16, id: &str) -> Option<Node> {
        self.objects.repo_of(kind, host, port, id)
    }

    fn pull_head(&self, kind: Kind, host: &str, port: u16, pull: PullRef<'_>) -> Option<PullHead> {
        self.objects.pull_head(kind, host, port, pull)
    }

    fn branch_tip(&self, kind: Kind, host: &str, port: u16, r: &str, b: &str) -> Option<String> {
        self.objects.branch_tip(kind, host, port, r, b)
    }

    fn ci_ref(&self, kind: Kind, host: &str, port: u16, r: &str, o: CiObject) -> Option<CiRef> {
        self.objects.ci_ref(kind, host, port, r, o)
    }

    fn has_open_request(&self, _: Kind, _: &str, _: u16, _: &str, branch: &str) -> Option<bool> {
        self.asked.lock().unwrap().push(branch.to_owned());
        self.open
    }
}

/// chat-a, which left [`TIP`] on `mine` of `acme/app` and on `work` of `group/proj`: request 7 of
/// each is from it.
struct World {
    scene: Scene,
    listed: Arc<Listed>,
    /// The branches the forge was asked of an open request from.
    looked_for: Arc<Mutex<Vec<String>>>,
}

fn world(waits: Option<HeadWaits>, open: Option<bool>) -> World {
    let looked_for = Arc::new(Mutex::default());
    let objects = Forge {
        objects: ObjectsWithHeads::default()
            .pull_at("acme/app", "PR_7", 7, "acme/app", "mine", TIP)
            .pull_at("group/proj", "MR_7", 7, "group/proj", "work", TIP)
            .branch_at("acme/app", "mine", TIP),
        open,
        asked: Arc::clone(&looked_for),
    };
    let listed = Arc::new(Listed {
        waits,
        asked: Mutex::default(),
        moving: Mutex::default(),
    });
    let heads = Arc::clone(&listed);
    let scene = Scene::with_dispatchable_workflows(
        objects,
        &[("mine", TIP)],
        &[("github.com", ID)],
        &["ci.yml"],
        move |proxy| proxy.with_queued_heads(heads),
    );
    scene.advertise("github.com", "acme/app", &["main", "mine", "theirs"]);
    World {
        scene,
        listed,
        looked_for,
    }
}

const PUSH: &str = "/acme/app.git/git-receive-pack";

impl World {
    fn pushes(&self, commands: &[(&str, &str)]) -> Outcome {
        self.scene
            .send("POST", "github.com", PUSH, &push_body(commands))
    }

    /// The four writes that bring the base into request 7's head.
    fn updates_the_head(&self) -> Vec<(&'static str, Outcome)> {
        let graphql = |method: &str| {
            let input = json!({"pullRequestId": "PR_7", "updateMethod": method});
            graphql(
                "mutation($input:UpdatePullRequestBranchInput!){updatePullRequestBranch(input:\
                 $input){pullRequest{id}}}",
                json!({ "input": input }),
            )
        };
        let api = |method, host, target, body: &[u8]| self.scene.send(method, host, target, body);
        vec![
            (
                "update-branch",
                api(
                    "PUT",
                    "api.github.com",
                    "/repos/acme/app/pulls/7/update-branch",
                    b"{}",
                ),
            ),
            (
                "updatePullRequestBranch, MERGE",
                api("POST", "api.github.com", "/graphql", &graphql("MERGE")),
            ),
            (
                "updatePullRequestBranch, REBASE",
                api("POST", "api.github.com", "/graphql", &graphql("REBASE")),
            ),
            (
                "GitLab's rebase",
                api(
                    "PUT",
                    "gitlab.com",
                    "/api/v4/projects/42/merge_requests/7/rebase",
                    b"",
                ),
            ),
        ]
    }
}

/// R-053: the push is refused before it is sent, whatever else it moves, and the chat is told what to
/// do in the words for what waits.
#[test]
fn a_push_from_a_queued_head_is_refused_and_says_what_to_do() {
    purlis_core::unsteered!();
    for (waits, refusal, way_out) in [
        (
            HeadWaits::Queued,
            Refusal::HeadQueued,
            "Leave the queue first, then push again in a minute.",
        ),
        (
            HeadWaits::QueueUnread,
            Refusal::HeadQueueUnread,
            "The person can let it go in the window.",
        ),
        (
            HeadWaits::Pressed,
            Refusal::HeadPressed,
            "Read the request in a minute, and push again if it is still open.",
        ),
        (
            HeadWaits::BeingGiven,
            Refusal::HeadBeingGiven,
            "Push again in a minute if it is still this chat's.",
        ),
    ] {
        let world = world(Some(waits), None);
        for commands in [
            &[("update", "refs/heads/mine")][..],
            &[("create", "refs/heads/new"), ("update", "refs/heads/mine")],
        ] {
            let out = world.pushes(commands);
            assert!(is_refused(&out, refusal), "{waits:?} {commands:?}: {out:?}");
        }
        let asked = world.listed.asked.lock().unwrap().clone();
        let at = ("github.com".to_owned(), 443, "acme/app".to_owned());
        assert_eq!(asked[0], (at.0, at.1, at.2, TIP.to_owned()));
        assert!(refusal.advice().unwrap().ends_with(way_out), "{refusal:?}");
        assert!(world.looked_for.lock().unwrap().is_empty());
    }
}

/// A branch of another chat's whose head is queued is refused as queued: no Allow would let the push
/// through, so the person is not asked for one.
#[test]
fn a_push_to_anothers_queued_head_asks_the_person_nothing() {
    purlis_core::unsteered!();
    let queued = world(Some(HeadWaits::Queued), None);
    let out = queued.pushes(&[("update", "refs/heads/theirs")]);
    assert!(is_refused(&out, Refusal::HeadQueued), "{out:?}");
}

/// A push from a commit no queue holds is carried, and one that makes a branch starts from none.
#[test]
fn a_push_from_a_head_that_is_not_queued_is_carried() {
    purlis_core::unsteered!();
    let world = world(None, None);
    let out = world.pushes(&[("update", "refs/heads/mine")]);
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    world.listed.asked.lock().unwrap().clear();
    let out = world.pushes(&[("create", "refs/heads/new")]);
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    assert!(world.listed.asked.lock().unwrap().is_empty());
    assert!(world.looked_for.lock().unwrap().is_empty());
}

/// An update-branch and a rebase move the head as a push does. A workflow run on the branch moves
/// nothing, so it is carried.
#[test]
fn the_forge_does_not_move_a_queued_head_for_a_chat() {
    purlis_core::unsteered!();
    for (what, out) in world(None, None).updates_the_head() {
        assert!(matches!(out, Outcome::Forward(_)), "{what}: {out:?}");
    }
    let queued = world(Some(HeadWaits::Queued), None);
    for (what, out) in queued.updates_the_head() {
        assert!(is_refused(&out, Refusal::HeadQueued), "{what}: {out:?}");
    }
    let out = queued.scene.send(
        "POST",
        "api.github.com",
        "/repos/acme/app/actions/workflows/ci.yml/dispatches",
        br#"{"ref":"mine"}"#,
    );
    assert!(matches!(out, Outcome::Forward(_)), "a dispatch: {out:?}");
}

/// R-055: while the list does not read, a push to a branch with an open request, or one the forge
/// does not say of, is refused, and the chat is told which file does not read.
#[test]
fn a_push_to_a_branch_with_an_open_request_waits_while_the_list_does_not_read() {
    purlis_core::unsteered!();
    for open in [Some(true), None] {
        let world = world(Some(HeadWaits::ListUnread), open);
        let out = world.pushes(&[("update", "refs/heads/mine")]);
        assert!(
            is_refused(&out, Refusal::QueueListUnread),
            "{open:?}: {out:?}"
        );
        assert_eq!(*world.looked_for.lock().unwrap(), ["mine"]);

        let s = &world.scene;
        let head = RequestHead::new("POST", "github.com", 443, PUSH);
        let said = |sentinel: &str| {
            let sent = headers(Auth::Bearer(sentinel));
            s.proxy
                .refused_said(&s.a, &head, &sent, Refusal::QueueListUnread)
        };
        assert_eq!(
            said(s.a_sentinel.expose()).as_deref(),
            Some(
                "purlis can't read its list of requests in a merge queue \
                 (`/data/merge-queued/0a1b.json`), and this branch has an open request, or may have \
                 one, so nothing was sent. Only the person can repair it; tell them so."
            )
        );
        let told = said(s.b_sentinel.expose()).unwrap_or_default();
        assert!(!told.contains(LIST), "another caller is told no path");
    }

    let world = world(Some(HeadWaits::ListUnread), Some(false));
    let out = world.pushes(&[("update", "refs/heads/mine")]);
    assert!(matches!(out, Outcome::Forward(_)), "none is open: {out:?}");
}

/// R-055: an update-branch or a rebase names the request, so it waits without asking the forge.
#[test]
fn a_requests_head_is_not_updated_while_the_list_does_not_read() {
    purlis_core::unsteered!();
    let world = world(Some(HeadWaits::ListUnread), Some(false));
    for (what, out) in world.updates_the_head() {
        assert!(
            is_refused(&out, Refusal::QueueListUnread),
            "{what}: {out:?}"
        );
    }
    assert!(world.looked_for.lock().unwrap().is_empty());
}

/// #11212: a retarget refused while the list does not read names the file to the chat it is of, and to
/// no other caller.
#[test]
fn a_retarget_refused_while_the_list_does_not_read_names_the_file() {
    purlis_core::unsteered!();
    let world = world(Some(HeadWaits::ListUnread), None);
    let s = &world.scene;
    let head = RequestHead::new("PATCH", "api.github.com", 443, "/repos/acme/app/pulls/7");
    let said = |sentinel: &str| {
        let sent = headers(Auth::Bearer(sentinel));
        s.proxy
            .refused_said(&s.a, &head, &sent, Refusal::RetargetWhileListUnread)
    };
    assert_eq!(
        said(s.a_sentinel.expose()).as_deref(),
        Some(
            "purlis can't read its list of requests in a merge queue \
             (`/data/merge-queued/0a1b.json`), and this request may be in it, so its base was not \
             changed. Only the person can repair it; tell them so."
        )
    );
    let told = said(s.b_sentinel.expose()).unwrap_or_default();
    assert!(!told.contains(LIST), "another caller is told no path");
}

/// #11212: the commit a push, an update-branch or a rebase moves is on its way for as long as the
/// carried request is held, which the route does until the forge answers, and never for one refused.
#[test]
fn a_carried_write_keeps_its_head_on_its_way_until_it_is_answered() {
    purlis_core::unsteered!();
    let free = world(None, None);
    let mut writes = free.updates_the_head();
    writes.push(("push", free.pushes(&[("update", "refs/heads/mine")])));
    for (_, outcome) in &writes {
        assert!(matches!(outcome, Outcome::Forward(_)), "{outcome:?}");
    }
    assert_eq!(free.listed.on_their_way(), vec![TIP; writes.len()]);
    drop(writes);
    assert!(free.listed.on_their_way().is_empty());

    let queued = world(Some(HeadWaits::Queued), None);
    let refused = (
        queued.updates_the_head(),
        queued.pushes(&[("update", "refs/heads/mine")]),
    );
    assert!(queued.listed.on_their_way().is_empty(), "nothing was sent");
    drop(refused);
}
