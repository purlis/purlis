// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge carried without the person always gets its ending** (#10664): at launch, where purlis
//! was killed before the forge's answer, and on the watch, where the forge queued it. Each journey
//! is on the harness above, and reads the chat's log, the Inbox and what the chats are told.

use std::sync::atomic::{AtomicBool, Ordering};

use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeError};

use super::*;

/// The fake, asked as [`OverTheFake`] asks it, which keeps what it was asked and can be down.
struct Listed {
    over: Arc<OverTheFake>,
    down: AtomicBool,
    asked: Mutex<Vec<String>>,
}

impl Listed {
    fn of(world: &Lineage, down: bool) -> Arc<Self> {
        Arc::new(Self {
            over: Arc::clone(&world.over),
            down: AtomicBool::new(down),
            asked: Mutex::default(),
        })
    }

    /// Whether the forge was asked about request `number`.
    fn asked_of(&self, number: u64) -> bool {
        let named = [format!("pulls/{number}\""), format!("\"{number}\"")];
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .any(|call| named.iter().any(|named| call.contains(named)))
    }
}

impl Transport for Listed {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        self.asked.lock().unwrap().push(format!("{call:?}"));
        if self.down.load(Ordering::SeqCst) {
            return Err(NoAnswer::Timeout("the forge is down".to_owned()));
        }
        self.over.send(forge, call)
    }

    fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError> {
        self.over.check_auth(forge)
    }
}

pub(super) type Told = Arc<Mutex<Vec<(u32, String)>>>;

impl Lineage {
    /// A line of chat `chat`'s log for the merge of request `number` at `head`, sent `ago` seconds
    /// ago, and nothing after it: purlis was killed before the forge's answer was read.
    fn killed_after_sending(&self, chat: u32, (number, head): (u64, &str), ago: i64) {
        let id = self.lasting(chat);
        let log = enforcement::log_file(self.held.root(), &id).expect("a log");
        std::fs::create_dir_all(log.parent().expect("its folder")).expect("its folder");
        let at = jiff::Timestamp::now()
            .checked_sub(jiff::SignedDuration::from_secs(ago))
            .expect("a time")
            .strftime("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let line = json!({
            "at": at, "rule": RULE_MERGE_HOLD, "family": "guards.merge", "chat": id,
            "host": "github.com/acme/app", "request": number, "head": head,
        });
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .expect("the log");
        writeln!(file, "{line}").expect("its line");
    }

    /// The endings of chat `chat`'s log, waited for until there are `many`.
    fn endings_once(&self, chat: u32, many: usize) -> Vec<String> {
        eventually(|| Some(self.endings(chat)).filter(|all| all.len() >= many))
            .unwrap_or_else(|| self.endings(chat))
    }

    /// The person's own merge or close of `request` on the forge.
    fn on_the_forge(&self, method: &str, path: &str, body: &Value) {
        let url = format!("https://api.github.com/repos/acme/app/pulls/{path}");
        let (status, said) = self.over.ask(method, &url, Some(body));
        assert_eq!(status, 200, "{said}");
    }

    /// Everything each chat is told of its asks and merges from now on.
    pub(super) fn chats_are_told(&self) -> Told {
        let told = Told::default();
        let keep = Arc::clone(&told);
        self.held
            .chats()
            .tell_network_words_to(Arc::new(move |chat, outcome| {
                keep.lock().unwrap().push((chat, outcome.line()));
            }));
        told
    }

    /// The watch looks `rounds` times.
    pub(super) fn watches(&self, rounds: usize) {
        for _ in 0..rounds {
            crate::mergeholds::MergeHolds::watch_round_in_a_test(&self.held);
        }
    }

    /// The fake's merge queue merges what waits in it.
    fn the_queue_merges(&self) {
        for _ in 0..3 {
            let minute = std::time::Duration::from_secs(60);
            self.fake.clock().advance(minute);
            let _ = self.fake.merge_queue().entries("main");
        }
        assert!(self.fake.merge_queue().entries("main").is_empty());
    }
}

/// A steward's enqueue of its task's request, carried: the world, the task and the request.
fn an_enqueue_is_carried() -> (Lineage, u32, Opened) {
    let world = Lineage::new(merges_in(Mode::Off));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let (status, said) = world.enqueues(world.steward, &request, &request.head);
    assert_eq!(status, 200, "{said}");
    assert_eq!(world.endings(world.steward), ["queued"]);
    (world, task, request)
}

/// R-151, R-269: purlis was killed between the send and the answer, and the forge had merged it.
#[test]
fn a_merge_purlis_was_killed_after_sending_is_completed_as_merged_at_the_next_launch() {
    let world = Lineage::new(merges_in(Mode::Off));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let of = (request.number, request.head.as_str());
    world.killed_after_sending(world.steward, of, 60 * 60);
    let merge = json!({ "sha": request.head, "merge_method": "merge" });
    world.on_the_forge("PUT", &format!("{}/merge", request.number), &merge);
    assert!(world.updates().is_empty());

    let world = world.restarts();

    assert_eq!(world.endings_once(world.steward, 1), ["merged"]);
    let kept = world.updates();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let steward = world.held.chats().shown_name(world.steward).expect("named");
    let said = format!("`{steward}` merged request {}", request.number);
    assert!(kept[0].says.starts_with(&said), "{kept:?}");
    assert_eq!(kept[0].session, Some(world.steward));

    // Its ending is in the log, so the next launch asks the forge nothing and says nothing.
    let listed = Listed::of(&world, false);
    let world = world.restarts_asking(Arc::clone(&listed) as Arc<_>);
    let after = Listed::of(&world, false);
    let world = world.restarts_asking(after as Arc<_>);
    assert!(!listed.asked_of(request.number), "{:?}", listed.asked);
    assert_eq!(world.endings(world.steward), ["merged"]);
    assert_eq!(world.updates().len(), 1);
}

/// R-151: killed between the send and the answer, and the forge had merged nothing.
#[test]
fn a_merge_purlis_was_killed_after_sending_that_did_not_merge_ends_as_the_request_stands() {
    let world = Lineage::new(merges_in(Mode::Off));
    let task = world.dispatches("add the parser");
    let open = world.opens_a_request(task, "parser.rs");
    let other = world.dispatches("add the lexer");
    let closed = world.opens_a_request(other, "lexer.rs");
    for request in [&open, &closed] {
        let of = (request.number, request.head.as_str());
        world.killed_after_sending(world.steward, of, 60);
    }
    let close = json!({ "state": "closed" });
    world.on_the_forge("PATCH", &closed.number.to_string(), &close);

    let world = world.restarts();

    let mut endings = world.endings_once(world.steward, 2);
    endings.sort();
    assert_eq!(endings, ["no answer", "refused the request is closed"]);
    assert_eq!(world.updates().len(), 2);
    assert!(!world.is_merged(&open));
}

/// R-032: killed before the forge's answer that it queued the request, which the launch enters in
/// the watch of the queue, so its last ending still comes.
#[test]
fn a_merge_purlis_was_killed_after_queueing_is_watched_again_to_its_last_ending() {
    let world = Lineage::new(merges_in(Mode::Off));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let of = (request.number, request.head.as_str());
    world.killed_after_sending(world.steward, of, 60);
    let queue = world.fake.merge_queue();
    queue.enqueue(request.number).expect("queued");

    let world = world.restarts();

    assert_eq!(world.endings_once(world.steward, 1), ["queued"]);
    let waits =
        crate::mergeholds::waits_in(&*world.held, "github.com", 443, "acme/app", request.number);
    assert_eq!(
        waits,
        Some(purlis_core::forge::proxy::MergeWaits::Queued),
        "a retarget of it is refused"
    );
    world.the_queue_merges();
    world.watches(1);
    assert_eq!(world.endings(world.steward), ["queued", "merged"]);
    assert_eq!(world.updates().len(), 2);
}

/// R-269: only a line younger than an Update is kept is read of the forge, and a read that fails
/// writes nothing and is made again at the next launch.
#[test]
fn a_launch_reads_only_the_young_lines_and_tries_a_failed_read_at_the_next() {
    let world = Lineage::new(merges_in(Mode::Off));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let day = 24 * 60 * 60;
    for _ in 0..500 {
        world.killed_after_sending(world.steward, (4242, &"4".repeat(40)), day + 60);
    }
    let of = (request.number, request.head.as_str());
    world.killed_after_sending(world.steward, of, 60 * 60);

    let down = Listed::of(&world, true);
    let world = world.restarts_asking(Arc::clone(&down) as Arc<_>);
    eventually(|| down.asked_of(request.number).then_some(())).expect("it is read");
    assert_eq!(world.endings(world.steward), Vec::<String>::new());
    assert!(world.updates().is_empty());

    let up = Listed::of(&world, false);
    let world = world.restarts_asking(Arc::clone(&up) as Arc<_>);
    assert_eq!(world.endings_once(world.steward, 1), ["no answer"]);
    assert!(up.asked_of(request.number));
    for listed in [&down, &up] {
        assert!(!listed.asked_of(4242), "an old line is not read");
    }
}

/// R-032: the merge queue merges what a chat queued without the person: the log's last ending and a
/// second Update say so, and the first is left as it is.
#[test]
fn a_queued_merge_that_merges_gets_its_last_ending_and_a_second_update() {
    let (world, _, request) = an_enqueue_is_carried();
    let first = world.updates();
    world.the_queue_merges();

    world.watches(2);

    assert_eq!(world.endings(world.steward), ["queued", "merged"]);
    let kept = world.updates();
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!(kept[0], first[0]);
    let steward = world.held.chats().shown_name(world.steward).expect("named");
    assert_eq!(
        kept[1].says,
        format!(
            "Request {} of `acme/app`, queued at `{}` by `{steward}`, merged.",
            request.number,
            &request.head[..12]
        )
    );
    assert_eq!(kept[1].key, format!("{}:ended", first[0].key));

    let world = world.restarts();
    world.watches(1);
    assert_eq!(world.endings(world.steward), ["queued", "merged"]);
    assert_eq!(world.updates().len(), 2, "said once");
}

/// R-032: a request the queue lets go is told to the chat that queued it and the chat that pushed
/// it, once each. Its vouch stands, and a second pinned enqueue is carried and has its own Update.
#[test]
fn a_bounce_is_told_to_both_chats_once_and_the_same_head_is_queued_again() {
    let world = Lineage::new(merges_in(Mode::Off));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let (status, said) = world.enqueues(world.steward, &request, &request.head);
    assert_eq!(status, 200, "{said}");
    let told = world.chats_are_told();
    let queue = world.fake.merge_queue();
    queue.dequeue(request.number).expect("it was queued");

    // One read of it out of the queue may be stale; the second is taken.
    world.watches(1);
    assert_eq!(world.endings(world.steward), ["queued"]);
    world.watches(3);

    assert_eq!(world.endings(world.steward), ["queued", "left the queue"]);
    let sentence = format!(
        "Request {} of `acme/app` left the merge queue at `{}` without merging. Its ready vouch \
         still stands; enqueue it again, pinned.",
        request.number,
        &request.head[..12]
    );
    let mut said = told.lock().unwrap().clone();
    said.sort();
    let mut chats = [world.steward, task];
    chats.sort_unstable();
    assert_eq!(said.len(), 2, "{said:?}");
    for ((chat, line), expected) in said.iter().zip(chats) {
        assert_eq!(*chat, expected, "{said:?}");
        assert!(line.contains(&sentence), "{line}");
    }
    let steward = world.held.chats().shown_name(world.steward).expect("named");
    assert_eq!(
        world.updates()[1].says,
        format!(
            "Request {} of `acme/app`, queued at `{}` by `{steward}`, left the merge queue without \
             merging.",
            request.number,
            &request.head[..12]
        )
    );
    assert_eq!(
        world.vouched_by(&request),
        [world.lasting_id(world.steward)]
    );

    let (status, said) = world.enqueues(world.steward, &request, &request.head);
    assert_eq!(status, 200, "{said}");
    assert_eq!(said.get("errors"), None, "{said}");
    assert_eq!(
        world.endings(world.steward),
        ["queued", "left the queue", "queued"]
    );
    assert_eq!(world.updates().len(), 3);
}

/// R-208: a push takes the request out of the queue and it is merged at that head: the second
/// Update says so, and the first is left as it is.
#[test]
fn a_queued_request_merged_at_another_head_is_said_so() {
    let (world, _, request) = an_enqueue_is_carried();
    let first = world.updates();
    let moved = world
        .fake
        .push_from_elsewhere(&request.branch, "more.rs", "more\n");
    world.fake.merge_queue().lift("main");
    let merge = json!({ "sha": moved, "merge_method": "merge" });
    world.on_the_forge("PUT", &format!("{}/merge", request.number), &merge);

    world.watches(2);

    let kept = world.updates();
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!(kept[0], first[0]);
    assert_eq!(
        kept[1].says,
        format!(
            "Request {} of `acme/app` merged at `{}`, not at the carried `{}`.",
            request.number,
            &moved[..12],
            &request.head[..12]
        )
    );
    assert_eq!(world.endings(world.steward), ["queued", "left the queue"]);
}

/// R-032: the request leaves the queue, its branch is pushed, and the chat queues the new head before
/// the watch has let the first go: each of the two merges has its own ending.
#[test]
fn a_head_queued_in_place_of_another_leaves_the_first_merge_its_ending() {
    let (world, task, request) = an_enqueue_is_carried();
    world.watches(1);
    let queue = world.fake.merge_queue();
    queue.dequeue(request.number).expect("it was queued");
    world.watches(1);
    let (_, head) = world.pushes(task, "more.rs");
    let moved = Opened { head, ..request };
    world
        .vouches(world.steward, &moved, &moved.head)
        .expect("the steward may vouch");
    let (status, said) = world.enqueues(world.steward, &moved, &moved.head);
    assert_eq!(status, 200, "{said}");
    assert_eq!(said.get("errors"), None, "{said}");

    world.watches(2);
    assert_eq!(
        world.endings(world.steward),
        ["queued", "queued", "left the queue"]
    );
    world.the_queue_merges();
    world.watches(1);
    assert_eq!(world.endings(world.steward).last().unwrap(), "merged");
    assert_eq!(world.updates().len(), 4);
}

/// R-054: the route's own enqueue lists the request, with the chat that merged and the chat that pushed
/// its head by their lasting ids, and a relaunch keeps them.
#[test]
fn a_carried_enqueue_lists_its_request_with_the_chats_that_merged_and_pushed_it() {
    let (world, task, request) = an_enqueue_is_carried();
    let chats = [world.lasting_id(world.steward), world.lasting_id(task)];
    let listed = |world: &Lineage| {
        let store = purlis_core::mergequeued::Store::at(world.dir.path().join("queued"));
        store.read(world.held.root()).expect("it reads")
    };
    let kept = listed(&world);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].queued.key.number, request.number);
    assert_eq!(kept[0].queued.key.head.as_str(), request.head);
    assert_eq!(kept[0].queued.key.base.as_str(), "main");
    assert_eq!(kept[0].carried, chats);
    assert_eq!(kept[0].chats, Vec::<String>::new());

    let world = world.restarts();
    world.watches(1);
    assert_eq!(listed(&world), kept);
}

/// R-056: a queued request said not ready at its head can still merge, so the chat that queued it and
/// the person are told, once, and how it ends is still told after.
#[test]
fn a_queued_request_said_not_ready_is_told_to_the_chat_that_queued_it_and_the_person() {
    let (world, _, request) = an_enqueue_is_carried();
    let clone = world.held.root().join("workspaces/alpha").join(CLONE);
    let another = a_chat_as(&world.held, &world.plane.root, Some("steward"), &clone);
    let told = world.chats_are_told();
    for _ in 0..2 {
        let not_ready = purlis_core::forge::requestvouch::Verdict::NotReady;
        world
            .says(another, &request, &request.head, not_ready)
            .expect("it may say so");
    }

    let said = told.lock().unwrap().clone();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, world.steward);
    let head = &request.head[..12];
    let sentence = format!(
        "Request {} of `acme/app` was said not ready at `{head}` after it was queued, and it can \
         still merge. Take it out of the merge queue, or tell the person.",
        request.number
    );
    assert!(said[0].1.contains(&sentence), "{said:?}");
    let steward = world.held.chats().shown_name(world.steward).expect("named");
    let kept = world.updates();
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!(
        kept[1].says,
        format!(
            "Request {} of `acme/app`, queued at `{head}` by `{steward}`, was said not ready after \
             it was queued. It can still merge.",
            request.number
        )
    );
    assert_eq!(world.endings(world.steward), ["queued"]);

    world.the_queue_merges();
    world.watches(2);
    assert_eq!(world.endings(world.steward), ["queued", "merged"]);
}

/// #11212: a request the person's own press queued, said not ready since, is told to the person as a
/// chat's own is, once, and as no merge made without them.
#[test]
fn a_request_the_persons_press_queued_said_not_ready_is_told_to_the_person() {
    let world = Lineage::new(merges_as_the_app_does());
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let (status, said) = world.enqueues(world.steward, &request, &request.head);
    assert_eq!(
        (status, world.asked()),
        (403, vec![world.steward]),
        "{said}"
    );
    world.the_person_merges(world.steward, &request);
    let entries = world.fake.merge_queue().entries("main");
    assert_eq!(entries.len(), 1, "the press queued it");
    world.keeps_no_update();

    let clone = world.held.root().join("workspaces/alpha").join(CLONE);
    let another = a_chat_as(&world.held, &world.plane.root, Some("steward"), &clone);
    for _ in 0..2 {
        let not_ready = purlis_core::forge::requestvouch::Verdict::NotReady;
        world
            .says(another, &request, &request.head, not_ready)
            .expect("it may say so");
    }

    let kept = world.updates();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        kept[0].says,
        format!(
            "Request {} of `acme/app`, queued at `{}`, was said not ready after it was queued. It \
             can still merge.",
            request.number,
            &request.head[..12]
        )
    );
    assert_eq!(json!(kept[0].kind), "merge-to-check");
    assert_eq!(kept[0].session, Some(world.steward));
    assert!(world.endings(world.steward).is_empty());
}

/// R-125: a merge ask that waited as purlis stopped is told to its chat as lost, once, as the project
/// opens again.
#[test]
fn a_chat_put_back_is_told_its_merge_ask_was_lost_once() {
    use purlis_core::askoutcome::{About, Answer};
    let world = Lineage::new(merges_in(Mode::Off));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    // What waits is recorded from the first launch on, once it has told what the last run left.
    let world = world.restarts();
    let holds = world.held.merge_holds();
    holds.raised_for_a_test(
        world.steward,
        purlis_core::mergehold::MergeKey {
            repo: "acme/app".try_into().expect("a repo"),
            number: request.number,
            head: request.head.as_str().try_into().expect("a commit"),
            base: "main".try_into().expect("a branch"),
        },
        crate::mergeholds::tests::facts(),
        purlis_core::forge::pr::Repo {
            forge: Forge::default_of(purlis_core::forge::Kind::GitHub),
            path: "acme/app".to_owned(),
        },
    );
    holds.keep_record();

    let mut world = world;
    for (launch, times) in [(1, 1), (2, 0)] {
        let told = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&told);
        let over = Arc::clone(&world.over) as Arc<_>;
        world = world.restarts_with(
            over,
            |_| (),
            move |held| {
                held.chats()
                    .tell_network_words_to(Arc::new(move |chat, outcome| {
                        if matches!(outcome.about, About::Merge { .. }) {
                            keep.lock().unwrap().push((chat, outcome.answer));
                        }
                    }));
            },
        );
        let told = told.lock().unwrap().clone();
        assert_eq!(
            told,
            vec![(world.steward, Answer::LostInRestart); times],
            "launch {launch}"
        );
    }
}

/// A vouched request of a task's, whose enqueue by the steward the forge meets as `answers`, with a
/// push of the task's to its head while it is on its way: the world, the task, the request, what
/// that push was answered, and what the steward was.
fn a_push_meets_an_enqueue_on_its_way(
    answers: Answers,
) -> (Lineage, u32, Opened, String, (u16, String)) {
    let world = Lineage::new(merges_in(Mode::Off));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let (_, _, ask) = world.commits(task, "lexer.rs");
    let pushed = Arc::new(Mutex::new(None));
    let (held, keep) = (Arc::clone(&world.held), Arc::clone(&pushed));
    *world.on_its_way.midway.lock().unwrap() = Some(Box::new(move || {
        *keep.lock().unwrap() = Some(crate::gitbroker::answer(&held, &ask));
        answers
    }));
    let said = told(world.enqueues(world.steward, &request, &request.head));
    let pushed = pushed.lock().unwrap().take().expect("the push was tried");
    let was_pushed = matches!(pushed, Answer::Said { code: 0, .. });
    let pushed = format!("{pushed:?}");
    assert!(!was_pushed, "{pushed}");
    (world, task, request, pushed, said)
}

/// Whether `world` lists nothing as queued on the disk.
fn lists_none(world: &Lineage) -> bool {
    let store = purlis_core::mergequeued::Store::at(world.dir.path().join("queued"));
    store.read(world.held.root()).expect("it reads").is_empty()
}

const LEAVE_FIRST: &str = "Leave the queue first, then push again in a minute.";

/// #11202: a push to the head while its enqueue is on its way to the forge is refused, so the request
/// is queued at the head that was vouched for.
#[test]
fn a_push_during_an_enqueues_round_trip_is_refused() {
    let (world, _, request, pushed, (status, said)) =
        a_push_meets_an_enqueue_on_its_way(Answers::Yes);
    assert!(pushed.contains(LEAVE_FIRST), "{pushed}");
    assert_eq!(status, 200, "{said}");
    assert_eq!(world.fake.merge_queue().entries("main").len(), 1);
    let tip = world.fake.tip(&request.branch);
    assert_eq!(tip.as_deref(), Some(&*request.head));
    assert_eq!(world.endings(world.steward), ["queued"]);
}

/// #11202: an enqueue the forge took and did not answer leaves its head listed: a later push is
/// refused, through a relaunch too, until the queue is done with it.
#[test]
fn an_enqueue_with_no_answer_leaves_its_head_listed_until_the_forge_says() {
    let (world, task, request, pushed, (status, said)) =
        a_push_meets_an_enqueue_on_its_way(Answers::Lost);
    assert!(pushed.contains(LEAVE_FIRST), "{pushed}");
    assert_eq!(status, 502, "{said}");
    assert_eq!(world.endings(world.steward), ["no answer"]);
    let (_, _, answer) = world.asks_to_push(task, "tokens.rs");
    assert!(format!("{answer:?}").contains(LEAVE_FIRST), "{answer:?}");

    let world = world.restarts();
    world.watches(1);
    assert!(!lists_none(&world));
    let queue = world.fake.merge_queue();
    queue.dequeue(request.number).expect("it was queued");
    world.watches(2);
    assert!(lists_none(&world));
}

/// #11202: an enqueue the forge refuses is listed no more, and the task pushes on.
#[test]
fn an_enqueue_the_forge_refuses_is_listed_no_more() {
    let (world, task, _, pushed, (status, said)) = a_push_meets_an_enqueue_on_its_way(Answers::No);
    assert!(pushed.contains(LEAVE_FIRST), "{pushed}");
    assert_eq!(status, 422, "{said}");
    assert!(lists_none(&world));
    world.pushes(task, "tokens.rs");
}

/// #11202: where the list of queued requests can't be written, the enqueue is not sent, and the person
/// is asked, with the file named.
#[test]
fn an_enqueue_that_cannot_be_listed_waits_for_the_person() {
    let world = Lineage::new(merges_in(Mode::Off));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    // A file where the folder of the lists would be.
    std::fs::write(world.dir.path().join("queued"), "").expect("written");

    let (status, said) = told(world.enqueues(world.steward, &request, &request.head));

    assert_eq!(status, 403, "{said}");
    assert!(
        said.contains("purlis can't write its list of requests in a merge queue (`"),
        "{said}"
    );
    assert!(world.fake.merge_queue().entries("main").is_empty());
    assert_eq!(world.asked(), [world.steward]);
    assert_eq!(world.endings(world.steward), Vec::<String>::new());
}
