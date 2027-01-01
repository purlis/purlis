// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! How far below a chat a request it merges may come from (`[merge_lineage]`, #10500): each way
//! `guards.merge` runs, by the project's own file, its accepted policy and the app's own records,
//! through the proxy.

use std::sync::{Arc, Mutex};

use super::refusal_tests::{sent_where, telling};
use super::tests::{app_plane, commit, press};
use super::*;
use crate::dispatchrecord::{self, Asker, ChatRef, Dispatches, Opening, Place, Worker, Worktree};
use crate::forge::createdbranches::{self, AtMerge, CreatedBranch, HeadToMerge, Via};
use crate::forge::proxy::{ChatId, HeldSink, Outcome};
use crate::forge::requestvouch::Vouched;
use crate::sandbox::policy::Locks;

/// The chats of one path: `TOP` gave `MIDDLE` its task, which gave `LOW` its own.
const TOP: &str = "01K6R00T00000000000000000A";
const MIDDLE: &str = "01K6R00T00000000000000000B";
const LOW: &str = "01K6R00T00000000000000000C";
const VOUCHED: &str = "01JB0000000000000000000009";

const PROJECT: &str = "the-project";
const KEY: &str = "[merge_lineage]\nreach = \"any\"\n";
const LOG: &str = "[policy]\nguards.merge = \"log\"\n";

/// The branch purlis cut for `LOW`, which `LOW` pushed: the head of request 7.
const HEAD: &str = "mine";

struct World {
    root: tempfile::TempDir,
    _home: crate::sandbox::local::OwnConfigHome,
    config: tempfile::TempDir,
}

impl World {
    /// The project whose committed file is `text`, accepted as it stands.
    fn under(text: &str) -> Self {
        let (root, home) = app_plane(text);
        press(root.path());
        let world = Self {
            root,
            _home: home,
            config: tempfile::tempdir().expect("a folder"),
        };
        world.gives(TOP, MIDDLE, "between");
        world.gives(MIDDLE, LOW, HEAD);
        let pushed = CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: HEAD.into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        };
        createdbranches::record_via(
            world.config.path(),
            PROJECT,
            LOW,
            &[pushed],
            Some(Via::Route),
        )
        .expect("recorded");
        world
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    /// Chat `asker` gives chat `worker` a task, on `branch`, which purlis cut for it.
    fn gives(&self, asker: &str, worker: &str, branch: &str) {
        let chat = |id: &str| ChatRef {
            chat: 1,
            id: Some(id.to_owned()),
            name: format!("chat {}", &id[id.len() - 1..]),
            persona: Some("builder".to_owned()),
        };
        let opening = Opening {
            mode: dispatchrecord::Mode::Task,
            asker: Asker {
                chat: chat(asker),
                workspace: Some("alpha".to_owned()),
                ..Asker::default()
            },
            persona: Some("builder".to_owned()),
            worker: Worker {
                chat: chat(worker),
                ..Worker::default()
            },
            task: None,
            place: Place {
                workspace: Some("alpha".to_owned()),
                worktree: Some(Worktree {
                    repo: "app".to_owned(),
                    piece: "work".to_owned(),
                    branch: Some(branch.to_owned()),
                    there_before: false,
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                ..Place::default()
            },
            brief: "do it".to_owned(),
            report_owed: true,
        };
        dispatchrecord::open(self.root(), opening, jiff::Timestamp::now()).expect("a dispatch");
    }

    /// Changes the branch folder of chat `worker`'s one dispatch.
    fn changes(&self, worker: &str, change: impl FnOnce(&mut Worktree)) {
        let mut record = dispatchrecord::list(self.root())
            .into_iter()
            .find(|one| one.worker.chat.id.as_deref() == Some(worker))
            .expect("its dispatch");
        change(record.place.worktree.as_mut().expect("its folder"));
        let path = dispatchrecord::dir(self.root()).join(format!("{}.json", record.id));
        std::fs::write(path, serde_json::to_string(&record).unwrap()).unwrap();
    }

    /// What `chat`'s merge of request 7, vouched for or not, comes to under `floors`.
    fn merges_under(&self, floors: ChatFloors, chat: &'static str, vouched: bool) -> Came {
        let asked = Arc::new(Mutex::new(0));
        let (root, config) = (self.root().to_owned(), self.config.path().to_owned());
        let standing = move |head: &HeadToMerge<'_>| {
            let dispatches = Dispatches::of(&root);
            let link =
                |owner: &createdbranches::Owner| dispatches.link_to(chat, owner, head.branch);
            let stands = createdbranches::merge_standing(&config, Some(PROJECT), chat, head, &link);
            AtMerge {
                vouched: if vouched {
                    Vouched::Ready(VOUCHED.to_owned())
                } else {
                    Vouched::Nobody
                },
                ..AtMerge::unvouched(stands)
            }
        };
        let stance = PolicyMergeStance::for_chat(self.root(), telling(floors));
        let pinned = format!(r#"{{"sha":"{}"}}"#, "1".repeat(40));
        let before = enforcement::RESOLUTIONS.with(std::cell::Cell::get);
        let out = sent_where(
            stance,
            Some(Box::new(Asks(asked.clone()))),
            Arc::new(standing),
            ("PUT", "/repos/acme/app/pulls/7/merge", &pinned),
        );
        let resolved = enforcement::RESOLUTIONS.with(std::cell::Cell::get) - before;
        let asked = *asked.lock().unwrap();
        match (out, asked) {
            (Outcome::Forward(_), 0) => Came::Carried { resolved },
            (Outcome::Held(held), 1) => Came::Asked(held.said),
            (Outcome::Held(held), 0) => Came::Refused(held.said),
            other => panic!("{other:?}"),
        }
    }

    fn merges(&self, chat: &'static str, vouched: bool) -> Came {
        self.merges_under(ChatFloors::fixed(None), chat, vouched)
    }

    /// How many lines the merging chat's enforcement log has.
    fn logged(&self) -> usize {
        enforcement::read_log(self.root(), "chat-1").len()
    }
}

/// Counts the merges the person is asked about.
struct Asks(Arc<Mutex<usize>>);

impl HeldSink for Asks {
    fn ask(&self, _: &ChatId, _: &crate::heldact::Requested) -> String {
        *self.0.lock().unwrap() += 1;
        "asked".to_owned()
    }
}

/// What a merge came to.
#[derive(Debug, PartialEq, Eq)]
enum Came {
    /// It was sent, the policy resolved this many times on the way.
    Carried { resolved: usize },
    /// The person was asked, and the chat was told this.
    Asked(String),
    /// Nobody was asked, and the chat was told this.
    Refused(String),
}

impl Came {
    fn is_carried(&self) -> bool {
        matches!(self, Self::Carried { .. })
    }

    /// Whether `guards.merge` alone held it, which gives no reason of its own.
    fn is_held_by_the_mode(&self) -> bool {
        *self == Self::Asked("asked".to_owned())
    }
}

/// A merge the person was asked about, held for `why`.
fn held_for(why: &str) -> Came {
    Came::Asked(format!("asked Held whatever `guards.merge` says: {why}."))
}

/// R-043, Q-M9: with the key accepted a chat two steps above merges a vouched head, under `log` and
/// `off`, with its line in its log. Unvouched, it is refused for that alone.
#[test]
fn with_the_key_a_chat_two_steps_above_merges_a_vouched_head_under_log_and_off() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    for mode in ["log", "off"] {
        let world = World::under(&format!("[policy]\nguards.merge = \"{mode}\"\n{KEY}"));
        let unvouched = world.merges(TOP, false);
        assert!(
            matches!(&unvouched, Came::Refused(said) if said.contains("has no ready vouch")),
            "{mode}: {unvouched:?}"
        );
        assert_eq!(world.logged(), 0, "{mode}");
        let vouched = world.merges(TOP, true);
        assert!(vouched.is_carried(), "{mode}: {vouched:?}");
        assert_eq!(world.logged(), 1, "{mode}");
    }
}

/// R-043, R-140: one step is the reach without the key, and with one committed that waits for its
/// Accept.
#[test]
fn without_the_key_a_chat_two_steps_above_is_held_and_told_it_is_more_than_one_step() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    let beyond = || held_for("this chat is above `chat C`, but more than one step");
    let world = World::under(LOG);
    assert_eq!(world.merges(TOP, true), beyond());
    assert!(world.merges(MIDDLE, true).is_carried(), "one step");
    commit(world.root(), &format!("{LOG}{KEY}"));
    assert_eq!(world.merges(TOP, true), beyond(), "it waits");
    press(world.root());
    assert!(world.merges(TOP, true).is_carried(), "accepted");
    commit(world.root(), LOG);
    assert_eq!(world.merges(TOP, true), beyond(), "taken out");
}

/// Q-M9: the key widens no mode that holds.
#[test]
fn the_key_carries_nothing_where_the_route_enforces_merges() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    for policy in [
        "[policy]\nguards.merge = \"enforce\"\n",
        "[policy]\ntemplate = \"watch\"\n",
    ] {
        let world = World::under(&format!("{policy}{KEY}"));
        assert!(enforcement::merge_lineage_in_force(world.root()));
        for chat in [TOP, MIDDLE, LOW] {
            let came = world.merges(chat, true);
            assert!(came.is_held_by_the_mode(), "{policy} {chat}: {came:?}");
        }
    }

    let world = World::under(&format!("{LOG}{KEY}"));
    crate::sandbox::policy::set_for_this_test(Locks::locking_enforcement(Family::GuardsMerge));
    let locked = [TOP, LOW].map(|chat| world.merges(chat, true));
    let in_force = enforcement::merge_lineage_in_force(world.root());
    crate::sandbox::policy::set_for_this_test(Locks::none());
    assert!(in_force, "the lock is on the mode alone");
    assert!(
        locked.iter().all(Came::is_held_by_the_mode),
        "an administrator's lock: {locked:?}"
    );
}

/// R-045, Q-M9: `lineage = "deny"` leaves a chat its own head and none below it, key or no key.
#[test]
fn where_lineage_is_denied_the_key_carries_a_chats_own_head_and_none_below_it() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    let world = World::under(&format!("{LOG}lineage = \"deny\"\n{KEY}"));
    let denied = || held_for("`[policy] lineage` is denied here");
    assert_eq!(world.merges(TOP, true), denied(), "two steps");
    assert_eq!(world.merges(MIDDLE, true), denied(), "one step");
    assert!(world.merges(LOW, true).is_carried(), "its own");
}

/// R-047: the key is the project's, and a chat whose own start or chain enforces `guards.merge` is
/// held for the person all the same.
#[test]
fn a_chat_whose_start_or_chain_enforces_merges_is_held_where_the_key_is_accepted() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    let world = World::under(&format!("{LOG}{KEY}"));
    let strict = enforcement::Resolved::strict().spelled();
    for chat in [TOP, LOW] {
        let chained = world.merges_under(ChatFloors::fixed(Some(&strict)), chat, true);
        assert!(chained.is_held_by_the_mode(), "its chain: {chained:?}");
        let floors = ChatFloors {
            started: Some(strict.clone()),
            ..ChatFloors::fixed(None)
        };
        let started = world.merges_under(floors, chat, true);
        assert!(started.is_held_by_the_mode(), "its start: {started:?}");
    }
    assert!(world.merges(TOP, true).is_carried(), "with neither");
}

/// R-043: the key reaches down one path. A chat beside the head's owner, and one beside a chat
/// above it, are above neither.
#[test]
fn with_the_key_a_sibling_and_an_uncle_of_the_heads_owner_are_held() {
    const SIBLING: &str = "01K6R00T00000000000000000D";
    const UNCLE: &str = "01K6R00T00000000000000000E";
    let _lifted = enforcement::lift_merge_lineage_gate();
    let world = World::under(&format!("{LOG}{KEY}"));
    world.gives(MIDDLE, SIBLING, "beside");
    world.gives(TOP, UNCLE, "further");
    for chat in [SIBLING, UNCLE] {
        assert_eq!(
            world.merges(chat, true),
            held_for(
                "`chat C` pushed the head of request 7; this chat didn't start it, nor did a task \
                 it started"
            ),
            "{chat}"
        );
    }
    assert!(world.merges(TOP, true).is_carried(), "the chat above both");
}

/// P-C2-1: the mode, whether lineage is allowed and the key come from one resolution, so no merge
/// is decided by two policies.
#[test]
fn one_merge_resolves_the_policy_once() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    let world = World::under(&format!("{LOG}{KEY}"));
    assert_eq!(world.merges(TOP, true), Came::Carried { resolved: 1 });
}

/// R-044: beyond one step, the head must be the branch purlis cut for the task that pushed it. One
/// step below it is as it was (the ruling of 2026-12-31): a task given on a branch that was there
/// is its asking chat's to merge.
#[test]
fn a_head_purlis_did_not_cut_for_the_task_is_held_beyond_one_step() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    let not_cut = || held_for("`mine` was not cut by a chat in this lineage");
    let there_before = |tree: &mut Worktree| tree.there_before = true;
    let another = |tree: &mut Worktree| tree.branch = Some("another".to_owned());
    for policy in [LOG.to_owned(), format!("{LOG}lineage = \"deny\"\n")] {
        let world = World::under(&format!("{policy}{KEY}"));
        world.changes(LOW, there_before);
        assert_eq!(world.merges(TOP, true), not_cut(), "there before: {policy}");
        world.changes(LOW, another);
        assert_eq!(world.merges(TOP, true), not_cut(), "another's: {policy}");
        assert_eq!(world.merges(MIDDLE, true), not_cut(), "one step: {policy}");
    }

    let world = World::under(&format!("{LOG}{KEY}"));
    world.changes(LOW, there_before);
    assert!(world.merges(MIDDLE, true).is_carried(), "one step");
}

/// R-232: a branch that was there before is the head owner's where a give names it the receiver, at
/// the give and after its own next push.
#[test]
fn a_head_its_pusher_was_given_is_carried_beyond_one_step_though_it_was_there_before() {
    const OLD_OWNER: &str = "01K6R00T00000000000000000D";
    let _lifted = enforcement::lift_merge_lineage_gate();
    let world = World::under(&format!("{LOG}{KEY}"));
    world.changes(LOW, |tree| tree.there_before = true);
    assert!(!world.merges(TOP, true).is_carried(), "not given");
    let branch = CreatedBranch {
        host: "github.com".into(),
        repo: "acme/app".into(),
        repo_id: Some(7),
        branch: HEAD.into(),
        tip: "1".repeat(40),
        fast_forward_only: false,
    };
    let given = createdbranches::Given {
        by: TOP.to_owned(),
        from: OLD_OWNER.to_owned(),
    };
    let config = world.config.path();
    createdbranches::record_give(config, PROJECT, LOW, &given, &branch).expect("recorded");
    assert!(world.merges(TOP, true).is_carried(), "at the give");
    assert!(world.merges(LOW, true).is_carried(), "its own");
    createdbranches::record_via(config, PROJECT, LOW, &[branch], Some(Via::Route))
        .expect("recorded");
    assert!(world.merges(TOP, true).is_carried(), "after its push");
    world.changes(LOW, |tree| tree.branch = Some("another".to_owned()));
    assert!(
        !world.merges(TOP, true).is_carried(),
        "its task is on another"
    );
}

/// R-045: a dispatch record on the way that does not read holds the merge, at any distance.
#[test]
fn a_dispatch_record_on_the_way_that_does_not_read_holds_the_merge_and_is_said() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    let unread = || held_for("a dispatch record on the way to `chat C` can't be read");
    let world = World::under(&format!("{LOG}{KEY}"));
    let stray = dispatchrecord::dir(world.root()).join(format!("{}.json", dispatchrecord::mint()));
    let names = |chat: &str| std::fs::write(&stray, format!("{{\"id\":\"{chat}\"")).unwrap();
    names(MIDDLE);
    assert_eq!(world.merges(TOP, true), unread(), "between them");
    names(LOW);
    assert_eq!(world.merges(TOP, true), unread(), "the head's");
    assert_eq!(world.merges(MIDDLE, true), unread(), "one step");
    // One that says it was worked by a chat not on the way is no doubt about it. One that does not
    // say whose it is may be any chat's (#11212).
    const ELSEWHERE: &str = "01K6R00T00000000000000000Z";
    let elsewhere = format!("{{\"worker\":{{\"id\":\"{ELSEWHERE}\"}},");
    std::fs::write(&stray, elsewhere).unwrap();
    assert!(world.merges(TOP, true).is_carried());
    names(ELSEWHERE);
    assert_eq!(world.merges(TOP, true), unread(), "it does not say whose");
    assert_eq!(world.merges(MIDDLE, true), unread(), "one step");
    // One that cannot be opened may be any chat's.
    std::fs::remove_file(&stray).unwrap();
    std::fs::create_dir(&stray).unwrap();
    assert_eq!(world.merges(TOP, true), unread(), "not opened");
}

/// R-256: whose the head is comes first, then the branch, then whether lineage is allowed.
#[test]
fn a_chat_that_is_not_above_is_told_that_and_not_that_lineage_is_denied() {
    let _lifted = enforcement::lift_merge_lineage_gate();
    let world = World::under(&format!("{LOG}lineage = \"deny\"\n{KEY}"));
    assert_eq!(
        world.merges("01K6R00T00000000000000000Z", true),
        held_for(
            "`chat C` pushed the head of request 7; this chat didn't start it, nor did a task it \
             started"
        )
    );
}
