// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a merge or an enqueue comes to by its vouch** (#10660, #10661), on the route the app
//! gives a chat: `guards.merge` is `log`, the records are the app's own, and the forge says the
//! head, the request and the base. Each case is asked of a REST merge and of an enqueue.

use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::forge::mergestance::PolicyMergeStance;
use purlis_core::forge::proxy::{
    CredentialError, CredentialSource, ForgeProxy, HeldSink, Inbound, ObjectRepo, Outcome,
    RequestHead, Unanswered,
};
use purlis_core::secrets::keyring::Secret;

use super::*;
use crate::anystep::AnyStep;
use crate::forgeroute::owning_by_the_record;

mod given;
mod into_a_base;

/// Where the forge says request 12 stands.
#[derive(Clone)]
struct Stands {
    sha: String,
    base: &'static str,
    /// Whether the forge's own rules protect the base: an error where they could not be read.
    protected: Result<bool, String>,
}

impl Stands {
    fn at(sha: &str) -> Self {
        Self {
            sha: sha.to_owned(),
            base: "main",
            protected: Ok(false),
        }
    }
}

struct SignedIn;

impl CredentialSource for SignedIn {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Pat,
            secret: Secret::new("a-token-for-a-test".to_owned()),
            account: None,
        })
    }
}

impl ObjectRepo for Stands {
    fn repo_of(&self, _: Kind, _: &str, _: u16, id: &str) -> Option<Node> {
        (id == "PR_12").then(|| Node::new(REPO, "PullRequest"))
    }
    fn pull_of(
        &self,
        kind: Kind,
        host: &str,
        port: u16,
        id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        Ok(self
            .repo_of(kind, host, port, id)
            .map(|node| (node.repo, REQUEST)))
    }
    fn pull_head(&self, _: Kind, _: &str, _: u16, _: PullRef<'_>) -> Option<PullHead> {
        Some(PullHead {
            repo: REPO.to_owned(),
            branch: BRANCH.to_owned(),
            oid: self.sha.clone(),
            deletes_on_merge: Some(false),
            number: Some(REQUEST),
            base_ref: Some(self.base.to_owned()),
        })
    }
}

/// How often the person was asked.
struct Asks(Arc<AtomicUsize>);

impl HeldSink for Asks {
    fn ask(&self, _: &ChatId, _: &purlis_core::heldact::Requested) -> String {
        self.0.fetch_add(1, Ordering::SeqCst);
        "asked".to_owned()
    }
}

/// What a merge came to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Came {
    Carried,
    /// The person was asked, once, and the chat was told this after it.
    Asked(String),
    /// Nobody was asked, and the chat was told this.
    Refused(String),
}

impl World {
    /// What `chat`'s merge of the head as it `stands` comes to, pinned to it: the same by REST
    /// and by the merge queue.
    fn merges_at(&self, chat: &str, stands: &Stands) -> Came {
        let [rest, queued] = [false, true].map(|queue| self.sends(chat, stands, queue));
        assert_eq!(rest, queued, "a merge and an enqueue are decided alike");
        rest
    }

    fn merges(&self, chat: &str) -> Came {
        self.merges_at(chat, &Stands::at(&head_sha()))
    }

    fn sends(&self, chat: &str, stands: &Stands, queue: bool) -> Came {
        let asks = Arc::new(AtomicUsize::new(0));
        let recorded: Arc<dyn Recorded> =
            Arc::new(ConfirmedRecorded::new(self.config.path().to_owned()));
        let stance = PolicyMergeStance::reading(|| purlis_core::enforcement::Mode::Log, |_, _| {});
        let (base, protected) = (stands.base, stands.protected.clone());
        let proxy = owning_by_the_record(
            ForgeProxy::new(Box::new(SignedIn), Box::new(stands.clone()))
                .with_forge_rules(Arc::new(move |_, _, branch| {
                    if branch == base {
                        protected.clone()
                    } else {
                        Ok(false)
                    }
                }))
                .with_held(Box::new(Asks(Arc::clone(&asks))))
                .with_merge_stance(Arc::new(stance)),
            &recorded,
            &self.project,
            chat,
            {
                let open = self.open.clone();
                Arc::new(move || open.clone())
            },
        );
        let repo = AllowedRepo::new(Kind::GitHub, HOST, 443, REPO, "main")
            .expect("a repo")
            .with_forge_id(ForgeRepoId::for_a_test(REPO_ID));
        let run = ChatId::new("run-of-the-merge");
        let sentinel = proxy.enrol(&run, vec![repo]);
        let sha = &stands.sha;
        let (method, target, body) = if queue {
            let query = format!(
                "mutation {{ enqueuePullRequest(input: {{pullRequestId: \"PR_12\", \
                 expectedHeadOid: \"{sha}\"}}) {{ clientMutationId }} }}"
            );
            ("POST", "/graphql", serde_json::json!({ "query": query }))
        } else {
            (
                "PUT",
                "/repos/acme/app/pulls/12/merge",
                serde_json::json!({ "sha": sha }),
            )
        };
        let head = RequestHead::new(method, "api.github.com", 443, target)
            .with_content_type(Some("application/json"));
        let headers = [
            ("Host", "api.github.com".to_owned()),
            ("Authorization", format!("Bearer {}", sentinel.expose())),
            ("Content-Type", "application/json".to_owned()),
        ]
        .map(|(name, value)| (name.to_owned(), value));
        let out = proxy.handle(
            &run,
            &Inbound {
                head: &head,
                headers: &headers,
                body: body.to_string().as_bytes(),
            },
        );
        match (out, asks.load(Ordering::SeqCst)) {
            (Outcome::Forward(_), 0) => Came::Carried,
            (Outcome::Held(held), 1) => Came::Asked(
                held.said
                    .strip_prefix("asked ")
                    .unwrap_or(&held.said)
                    .to_owned(),
            ),
            (Outcome::Held(held), 0) => Came::Refused(held.said),
            (out, asks) => panic!("asked {asks} times: {out:?}"),
        }
    }

    /// A vouch as the record holds it, whoever wrote it.
    fn line(&self, chat: &str, sha: &str, verdict: Verdict) {
        let vouch = Vouch {
            project_id: self.project_id(),
            host: HOST.to_owned(),
            repo_id: REPO_ID,
            branch: BRANCH.to_owned(),
            sha: sha.to_owned(),
            request: REQUEST,
            base_ref: "main".to_owned(),
            chat: chat.to_owned(),
            verdict,
            at: "2026-12-29T00:00:00Z".to_owned(),
        };
        requestvouch::record(self.config.path(), &vouch).expect("recorded");
    }

    /// `chat` pushed the branch, and left it at `sha`.
    fn moves_to(&self, chat: &str, sha: &str) {
        let made = CreatedBranch {
            host: HOST.to_owned(),
            repo: REPO.to_owned(),
            repo_id: Some(REPO_ID),
            branch: BRANCH.to_owned(),
            tip: sha.to_owned(),
            fast_forward_only: false,
        };
        createdbranches::record_via(
            self.config.path(),
            &self.project_id(),
            chat,
            &[made],
            Some(Via::Route),
        )
        .expect("recorded");
    }

    fn titled(mut self, chat: &str, title: &str) -> Self {
        let one = self
            .open
            .iter_mut()
            .find(|one| one.identity.id.as_deref() == Some(chat))
            .expect("an open chat");
        one.label = Some(title.to_owned());
        self
    }
}

fn refused(said: &str) -> Came {
    Came::Refused(said.to_owned())
}

/// R-171, whose asking chat is called `steward`.
const PUSHED_IT: &str = "Refused, and nobody was asked: request 12 of `acme/app` has no ready \
                         vouch at `abababababab`. This chat pushed it, so it can't vouch. \
                         `the steward` can.";

/// R-172, in the frame every hold has.
const NOBODY_CAN: &str = "Held whatever `guards.merge` says: this chat pushed the head of request \
                          12, and no chat started it, so none of its own can vouch. A chat in \
                          another lineage can, or the merge waits for the press in Asks. If \
                          purlis restarts, send the merge again.";

impl World {
    /// purlis cut the branch for the task's one dispatch, as it does for a real one's.
    fn cut(self) -> Self {
        for mut record in dispatchrecord::list(&self.project) {
            record.place.worktree = Some(dispatchrecord::Worktree {
                repo: "app".to_owned(),
                piece: "parser".to_owned(),
                branch: Some(BRANCH.to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            });
            let path = dispatchrecord::dir(&self.project).join(format!("{}.json", record.id));
            std::fs::write(path, serde_json::to_string(&record).expect("a record"))
                .expect("rewritten");
        }
        self
    }

    fn denies_lineage(self) -> Self {
        let toml = "[project]\nid = \"01K6R00T0000000000000000PR\"\n[policy]\nlineage = \"deny\"\n";
        std::fs::write(self.project.join("charter.toml"), toml).expect("its policy");
        self
    }
}

/// The steward, called so, its task and the task's head; and a chat of another lineage.
fn tasks_head() -> World {
    World::with_a_task(vec![mine(ANOTHER)])
        .cut()
        .titled(STEWARD, "the steward")
        .titled(ANOTHER, "the reader")
}

/// A head the steward, which the person started, pushed itself.
fn stewards_head() -> World {
    let world = World::new(vec![mine(STEWARD), mine(ANOTHER)]).titled(ANOTHER, "the reader");
    world.pushes(STEWARD);
    world
}

/// R-012, R-024, R-171.
#[test]
fn a_task_merges_its_own_head_only_once_it_is_vouched_for() {
    let world = tasks_head();
    assert_eq!(world.merges(TASK), refused(PUSHED_IT));
    world.said(STEWARD, Verdict::Ready);
    assert_eq!(world.merges(TASK), Came::Carried);
}

/// R-170: the chat above is told that it may vouch, and its own vouch is one.
#[test]
fn a_chat_above_merges_its_tasks_head_only_once_it_is_vouched_for() {
    let world = tasks_head();
    assert_eq!(
        world.merges(STEWARD),
        refused(
            "Refused, and nobody was asked: request 12 of `acme/app` has no ready vouch at \
             `abababababab`. This chat may vouch for it with `vouch`; then merge again, pinned."
        )
    );
    world.said(STEWARD, Verdict::Ready);
    assert_eq!(world.merges(STEWARD), Came::Carried);
}

/// #10668: the record names the chat below that pushed the head, and none for its own pusher.
#[test]
fn a_chat_above_is_told_whose_head_it_merges_and_the_pusher_is_not() {
    let world = tasks_head().titled(TASK, "the builder");
    let below = |chat: &str| {
        let sha = head_sha();
        let head = HeadToMerge {
            host: HOST,
            repo_id: REPO_ID,
            branch: BRANCH,
            sha: &sha,
            request: Some(REQUEST),
            base_ref: Some("main"),
        };
        ConfirmedRecorded::new(world.config.path().to_owned())
            .standing(&world.project, chat, &head, &world.open)
            .below
    };
    assert_eq!(
        below(STEWARD).map(|by| by.owner),
        Some(Some("the builder".to_owned()))
    );
    assert_eq!(below(TASK), None);
    assert_eq!(below(ANOTHER), None);
}

/// The steward's task gave a task of its own, which pushed the head: the steward is two steps above
/// it.
fn two_steps_below() -> World {
    let world = World::new(vec![
        mine(STEWARD),
        dispatched(TASK, STEWARD),
        dispatched(BELOW, STEWARD),
        mine(ANOTHER),
    ])
    .titled(BELOW, "the builder");
    world.dispatches(STEWARD, TASK);
    world.dispatches(TASK, BELOW);
    world.pushes(BELOW);
    world.cut()
}

/// R-248: a vouch from two steps above stays as the project takes `[merge_lineage]` out, and counts
/// for that chat's own merge at the same head once it is back.
#[test]
fn a_vouch_stays_after_merge_lineage_is_taken_out_and_counts_once_it_is_back() {
    let world = two_steps_below();
    let any_step = AnyStep::accepted(&world.project);
    assert!(
        matches!(world.merges(STEWARD), Came::Refused(said) if said.contains("no ready vouch")),
        "its reach is its own, and the vouch is what it wants"
    );
    world.said(STEWARD, Verdict::Ready);
    assert_eq!(world.merges(STEWARD), Came::Carried, "with the key");
    let vouched = world.vouches();
    assert_eq!(vouched.len(), 1);

    any_step.taken_out();
    assert_eq!(world.vouches(), vouched, "it stays");
    // The merge's reach is the key's; whose vouch counts never was.
    assert_eq!(world.at_the_merge(), ready(STEWARD));
    assert_eq!(world.merges(TASK), Came::Carried, "one step above");
    assert_eq!(
        world.merges(STEWARD),
        Came::Asked(
            "Held whatever `guards.merge` says: this chat is above `a chat`, but more than one \
             step."
                .to_owned()
        ),
        "without it"
    );

    any_step.put_back();
    assert_eq!(world.vouches(), vouched);
    assert_eq!(world.merges(STEWARD), Came::Carried, "it counts again");
}

/// Q-B3: as every build ships it, a merge from two steps above is held on the chat's own route,
/// whatever the project's key says and vouched for or not. Only the gate differs from the merge that
/// is carried.
#[test]
fn as_shipped_a_vouched_merge_from_two_steps_above_is_held_on_the_route() {
    let world = two_steps_below();
    let mut any_step = AnyStep::accepted(&world.project);
    world.said(STEWARD, Verdict::Ready);
    assert_eq!(world.merges(STEWARD), Came::Carried, "with the gate lifted");
    any_step.as_shipped();
    assert_eq!(
        world.merges(STEWARD),
        Came::Asked(
            "Held whatever `guards.merge` says: this chat is above `a chat`, but more than one \
             step."
                .to_owned()
        )
    );
}

/// R-241: a merge held for want of the key alone is told from one that something else holds too.
#[test]
fn a_merge_only_the_key_holds_is_told_from_one_that_wants_more() {
    let alone = |world: &World| {
        let recorded = ConfirmedRecorded::new(world.config.path().to_owned());
        let sha = head_sha();
        let head = HeadToMerge {
            host: HOST,
            repo_id: REPO_ID,
            branch: BRANCH,
            sha: &sha,
            request: Some(REQUEST),
            base_ref: Some("main"),
        };
        recorded.standing(&world.project, STEWARD, &head, &world.open)
    };
    let not_the_reach = |at: &createdbranches::AtMerge| {
        use createdbranches::{NotOwned, Standing};
        match &at.standing {
            Standing::Not(Some(NotOwned::MoreThanOneStep { the_key_alone, .. })) => *the_key_alone,
            other => panic!("{other:?}"),
        }
    };
    let world = two_steps_below();
    assert!(not_the_reach(&alone(&world)), "its branch and its lineage");

    // Another chat's record holds the base: said with the reach, for the proxy to weigh.
    let base = CreatedBranch {
        host: HOST.to_owned(),
        repo: REPO.to_owned(),
        repo_id: Some(REPO_ID),
        branch: "main".to_owned(),
        tip: "cd".repeat(20),
        fast_forward_only: false,
    };
    assert_eq!(alone(&world).base, None);
    createdbranches::record_via(
        world.config.path(),
        &world.project_id(),
        ANOTHER,
        &[base],
        Some(Via::Route),
    )
    .expect("recorded");
    assert!(alone(&world).base.is_some());

    let world = two_steps_below().denies_lineage();
    world.pushes(BELOW);
    assert!(!not_the_reach(&alone(&world)), "lineage is denied");
}

/// R-260: denying lineage leaves a chat its own head, and the asking chat its vouch for it.
#[test]
fn where_lineage_is_denied_the_asking_chats_vouch_still_carries_the_tasks_own_merge() {
    let world = tasks_head().denies_lineage();
    // The project's id changed with its policy, so the push is recorded under the one it has.
    world.pushes(TASK);
    assert_eq!(world.merges(TASK), refused(PUSHED_IT));
    world.said(STEWARD, Verdict::Ready);
    assert_eq!(world.merges(TASK), Came::Carried);
}

/// R-171 where the asking chat can't vouch either: no chat is named that would be refused.
#[test]
fn an_asking_chat_that_cannot_vouch_is_not_named_as_one_that_can() {
    let who = format!(
        "Refused, and nobody was asked: request 12 of `acme/app` has no ready vouch at \
         `abababababab`. This chat pushed it, so it can't vouch. {WHO}"
    );
    // It pushed the branch too.
    let world = tasks_head();
    world.pushes(STEWARD);
    world.pushes(TASK);
    assert_eq!(world.merges(TASK), refused(&who));
    // It has closed.
    let mut world = tasks_head();
    world.closes(STEWARD, true);
    assert_eq!(world.merges(TASK), refused(&who));
}

/// R-173, and S3's force-push away and back: a vouch is for one commit, and still is once the
/// head is that commit again.
#[test]
fn a_vouch_for_an_earlier_head_is_refused_naming_both_and_counts_again_once_it_is_back() {
    let world = tasks_head();
    world.said(STEWARD, Verdict::Ready);
    let moved = "cd".repeat(20);
    world.moves_to(TASK, &moved);
    let says = "Refused: the vouch is for an earlier head (`abababababab`, now `cdcdcdcdcdcd`). \
                Vouch for `cdcdcdcdcdcd`, then merge again, pinned.";
    assert_eq!(
        world.merges_at(STEWARD, &Stands::at(&moved)),
        refused(says),
        "one that may vouch"
    );
    assert_eq!(
        world.merges_at(TASK, &Stands::at(&moved)),
        refused(&format!(
            "{says} This chat pushed it, so it can't vouch. `the steward` can."
        )),
        "the one that pushed it"
    );
    world.moves_to(TASK, &head_sha());
    assert_eq!(world.merges(STEWARD), Came::Carried);
}

/// R-176, S3's retarget.
#[test]
fn a_vouch_for_a_base_the_request_no_longer_has_is_refused_and_says_so() {
    let world = tasks_head();
    world.said(STEWARD, Verdict::Ready);
    let elsewhere = Stands {
        base: "release",
        ..Stands::at(&head_sha())
    };
    assert_eq!(
        world.merges_at(STEWARD, &elsewhere),
        refused("Refused: request 12's base changed since the vouch. Vouch again.")
    );
    assert_eq!(world.merges(STEWARD), Came::Carried, "into the one it had");
}

/// R-175, as P-A1 and R-195 have it: only a new head, or the person, gets past a *not ready*, and
/// no other chat's *ready* is promised to.
#[test]
fn a_not_ready_refuses_every_merge_of_that_head_whatever_another_chat_said() {
    let says = |who: &str| {
        refused(&format!(
            "Refused: {who} said not ready at `abababababab`, and no other chat's ready changes \
             that. A new head can be pushed, or the person can merge it."
        ))
    };
    let mut world = tasks_head();
    world.said(STEWARD, Verdict::Ready);
    world.said(ANOTHER, Verdict::NotReady);
    world.said(STEWARD, Verdict::NotReady);
    world.said(STEWARD, Verdict::Ready);
    for chat in [STEWARD, TASK] {
        assert_eq!(world.merges(chat), says("the chat `the reader`"), "{chat}");
    }
    world.closes(ANOTHER, false);
    assert_eq!(
        world.merges(STEWARD),
        says("a chat purlis does not know"),
        "its chat is gone"
    );
    // What a copy of the project recorded, or any chat purlis does not know.
    let world = tasks_head();
    world.line(GONE, &head_sha(), Verdict::NotReady);
    assert_eq!(
        world.merges(STEWARD),
        says("a chat purlis does not know"),
        "a chat this project never had"
    );
    let moved = "cd".repeat(20);
    world.moves_to(TASK, &moved);
    world.line(STEWARD, &moved, Verdict::Ready);
    assert_eq!(
        world.merges_at(STEWARD, &Stands::at(&moved)),
        Came::Carried,
        "a new head"
    );
}

/// R-070 at the merge: a *ready* of a chat that has closed, or has pushed since, is none.
#[test]
fn a_ready_that_counts_no_more_carries_no_merge() {
    let mut world = tasks_head();
    world.said(ANOTHER, Verdict::Ready);
    assert_eq!(world.merges(TASK), Came::Carried);
    world.closes(ANOTHER, true);
    assert_eq!(world.merges(TASK), refused(PUSHED_IT), "it closed");

    let world = tasks_head();
    world.said(ANOTHER, Verdict::Ready);
    world.pushes(ANOTHER);
    world.pushes(TASK);
    assert_eq!(world.merges(TASK), refused(PUSHED_IT), "it pushed");
}

/// R-029, R-180: for any chat, whatever the lines that do read say.
#[test]
fn a_record_of_vouches_that_does_not_read_holds_every_merge_naming_the_path_and_the_line() {
    for (world, chat) in [(tasks_head(), TASK), (stewards_head(), STEWARD)] {
        world.said(ANOTHER, Verdict::Ready);
        assert_eq!(world.merges(chat), Came::Carried);
        let path = requestvouch::file_in(world.config.path());
        let whole = std::fs::read_to_string(&path).expect("the record");
        std::fs::write(&path, format!("{whole}not a vouch\n")).expect("a line");
        assert_eq!(
            world.merges(chat),
            Came::Asked(format!(
                "Held whatever `guards.merge` says: purlis can't read `{}` (line 2). Merges that \
                 need a vouch are held.",
                path.display()
            ))
        );
    }
}

/// R-026, R-172: the one merge with no vouch that asks the person.
#[test]
fn a_chat_the_person_started_has_its_own_unvouched_head_held_and_the_person_asked() {
    let world = stewards_head();
    assert_eq!(world.merges(STEWARD), Came::Asked(NOBODY_CAN.to_owned()));
    // One in another lineage can, as the sentence says.
    world.said(ANOTHER, Verdict::Ready);
    assert_eq!(world.merges(STEWARD), Came::Carried);
    // A vouch for an earlier head is none for this one.
    let moved = "cd".repeat(20);
    world.moves_to(STEWARD, &moved);
    assert_eq!(
        world.merges_at(STEWARD, &Stands::at(&moved)),
        Came::Asked(NOBODY_CAN.to_owned())
    );
    // And a not ready is refused, for the person to press past or a new head to lift (P-C1-4).
    world.line(ANOTHER, &moved, Verdict::NotReady);
    let came = world.merges_at(STEWARD, &Stands::at(&moved));
    assert!(
        matches!(&came, Came::Refused(said) if said.contains("said not ready")),
        "{came:?}"
    );
}

/// R-027: no other chat's own head asks the person, however little its record says.
#[test]
fn a_chat_the_person_did_not_plainly_start_is_refused_and_nobody_is_asked() {
    let own = |chat: Chat| {
        let world = World::new(vec![chat, mine(ANOTHER)]);
        world.pushes(TASK);
        world
    };
    let reopened = |root| {
        let mut chat = mine(TASK);
        chat.reopened = Some(ReopenedTask { by_person: true });
        chat.identity.root = root;
        chat
    };
    let of_steward = || CarriedRoot::Of(STEWARD.to_owned());
    let handoff = own(dispatched(TASK, STEWARD));
    handoff.asks(STEWARD, TASK, "steward", "alpha", Mode::Handoff);
    let another_persona = own(dispatched(TASK, STEWARD));
    another_persona.asks(STEWARD, TASK, "tester", "beta", Mode::Task);
    let unread = own(mine(TASK));
    std::fs::create_dir_all(dispatchrecord::dir(&unread.project)).expect("the store");
    std::fs::create_dir(
        dispatchrecord::dir(&unread.project).join("01K6R00T0000000000000000ZZ.json"),
    )
    .expect("a folder in a record's place");
    let dispatched_after_all = own(mine(TASK));
    dispatched_after_all.dispatches(STEWARD, TASK);
    let mut closed = own(mine(TASK));
    closed.closes(TASK, false);
    for (case, world) in [
        ("resumed", own(resumed(TASK, STEWARD, of_steward()))),
        (
            "resumed, its root unknown",
            own(resumed(TASK, GONE, CarriedRoot::Unknown)),
        ),
        (
            "resumed, and named its own root",
            own(resumed(TASK, GONE, CarriedRoot::Of(TASK.to_owned()))),
        ),
        ("reopened", own(reopened(Some(of_steward())))),
        ("reopened by an older build", own(reopened(None))),
        (
            "a task whose asking chat ended",
            own(dispatched(TASK, STEWARD)),
        ),
        ("a handoff", handoff),
        ("another persona's, in another workspace", another_persona),
        ("a dispatch record that can't be opened", unread),
        ("a dispatch names it", dispatched_after_all),
        ("a chat the app has no open record of", closed),
    ] {
        let came = world.merges(TASK);
        assert!(
            matches!(&came, Came::Refused(said) if said.contains("no ready vouch")),
            "{case}: {came:?}"
        );
    }
}

/// R-025: what held a merge before still asks the person, vouched for or not, and a chat is told
/// of that before it is sent for a vouch.
#[test]
fn a_merge_held_for_another_reason_still_asks_and_says_nothing_of_a_vouch() {
    let world = tasks_head();
    for vouched in [false, true] {
        if vouched {
            world.said(ANOTHER, Verdict::Ready);
        }
        // Whose head it is.
        let came = world.merges(ANOTHER);
        assert!(
            matches!(&came, Came::Asked(said) if said.contains("pushed the head of request 12")
                && !said.contains("vouch")),
            "vouched: {vouched}: {came:?}"
        );
        // A head that moved since.
        let moved = "cd".repeat(20);
        let came = world.merges_at(TASK, &Stands::at(&moved));
        assert!(
            matches!(&came, Came::Asked(said) if said.contains("the branch moved since")),
            "vouched: {vouched}: {came:?}"
        );
    }
}

/// #11202: whether a chat below pushed a head is read for the source branch's stored delete as for the
/// merge, from the app's own records. The steward may push its ended task's branch, and sets no
/// request to delete it: not while the record of pushes places the head, and not once a line of it
/// does not read, when the steward's standing to that head is not known.
#[test]
fn a_chat_above_never_sets_an_ended_tasks_branch_to_be_deleted_whatever_the_record_says() {
    const GITLAB: &str = "gitlab.com";
    let world = tasks_head();
    let made = CreatedBranch {
        host: GITLAB.to_owned(),
        repo: REPO.to_owned(),
        repo_id: Some(REPO_ID),
        branch: BRANCH.to_owned(),
        tip: head_sha(),
        fast_forward_only: false,
    };
    createdbranches::record_via(
        world.config.path(),
        &world.project_id(),
        TASK,
        &[made],
        Some(Via::Route),
    )
    .expect("recorded");
    for record in dispatchrecord::list(&world.project) {
        let ended = dispatchrecord::Ending::default();
        dispatchrecord::close(&world.project, &record.id, ended, jiff::Timestamp::now())
            .expect("the task has ended");
    }
    let recorded: Arc<dyn Recorded> =
        Arc::new(ConfirmedRecorded::new(world.config.path().to_owned()));
    let edits = |body: &str| {
        let proxy = owning_by_the_record(
            ForgeProxy::new(Box::new(SignedIn), Box::new(Stands::at(&head_sha()))),
            &recorded,
            &world.project,
            STEWARD,
            {
                let open = world.open.clone();
                Arc::new(move || open.clone())
            },
        );
        let repo = AllowedRepo::new(Kind::GitLab, GITLAB, 443, REPO, "main")
            .expect("a repo")
            .with_forge_id(ForgeRepoId::for_a_test(REPO_ID));
        let run = ChatId::new("run-of-the-edit");
        let sentinel = proxy.enrol(&run, vec![repo]);
        let target = format!("/api/v4/projects/{REPO_ID}/merge_requests/{REQUEST}");
        let head = RequestHead::new("PUT", GITLAB, 443, &target)
            .with_content_type(Some("application/json"));
        let headers = [
            ("Host", GITLAB.to_owned()),
            ("Authorization", format!("Bearer {}", sentinel.expose())),
            ("Content-Type", "application/json".to_owned()),
        ]
        .map(|(name, value)| (name.to_owned(), value));
        let inbound = Inbound {
            head: &head,
            headers: &headers,
            body: body.as_bytes(),
        };
        proxy.handle(&run, &inbound)
    };
    let own_tip = || recorded.own_tip(&world.project, STEWARD, GITLAB, REPO_ID, BRANCH);
    for damaged in [false, true] {
        if damaged {
            let record = createdbranches::file_in(world.config.path());
            let mut text = std::fs::read_to_string(&record).expect("the record");
            text.push_str("{\"host\n");
            std::fs::write(&record, text).expect("a line cut short");
        }
        assert!(own_tip().is_some(), "its to push, damaged: {damaged}");
        let out = edits(r#"{"title":"The parser"}"#);
        assert!(matches!(out, Outcome::Forward(_)), "{damaged}: {out:?}");
        let out = edits(r#"{"remove_source_branch":true}"#);
        assert!(
            matches!(
                out,
                Outcome::Refused(purlis_core::forge::proxy::Refusal::UnownedPullHead)
            ),
            "{damaged}: {out:?}"
        );
    }
}
