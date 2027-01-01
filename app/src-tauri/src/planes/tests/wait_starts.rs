// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a task's `done` report starts** (#10659): it waits on the open request of its branch, by
//! the forge's own fresh answer, and ends at its report as any task does where there is none. The
//! report is sent as `purlis dispatch report` sends it, and the forge is GitHub's fake
//! (`crates/fake-forge`), asked in-process.

use super::wake_rights::{dispatched_by, tells, was_sent, words_for};
use super::*;

use fake_forge::FakeForge;
use purlis_core::dispatchrecord::{self, Opening, Worktree};
use purlis_core::handback::Outcome;
use purlis_core::hookwire::{Answer, Ask, ReportBack, TaskReport};
use purlis_core::reopen::{HandedFrom, Owed};
use serde_json::{Value, json};

use crate::mergeholds::journey::{OverTheFake, git};

const BRANCH: &str = "task/build-the-form";
const PULLS: &str = "https://api.github.com/repos/acme/app/pulls";

/// A project whose workspace `alpha` has a clone of the fake's `acme/app`, and whose forge is that
/// fake.
struct World {
    _planes: Planes,
    held: Arc<Held>,
    host: Pretend,
    fake: Arc<FakeForge>,
    over: Arc<OverTheFake>,
    dir: tempfile::TempDir,
}

/// What a task dispatched by chat `asker`, which waits for its report, says of that.
fn owed_its_report_by(asker: u32) -> HandedFrom {
    HandedFrom {
        id: None,
        chat: asker,
        name: "asker".to_owned(),
        workspace: purlis_core::active::Place::PlaneRoot,
        report: Owed::Due,
        mode: purlis_core::dispatchdecision::Mode::Task,
        depth: 1,
        root: None,
        above: Some(vec![None]),
        by_person: false,
        long: false,
        policy: None,
    }
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (planes, _logs, held) = hibernating_on(&host, dir.path());
        let clone = held.root().join("workspaces/alpha/app");
        std::fs::create_dir_all(&clone).expect("the clone's folder");
        git(&clone, &["init", "-q"]);
        git(
            &clone,
            &["remote", "add", "origin", "https://github.com/acme/app.git"],
        );
        let inventory = purlis_core::inventory::path(held.root());
        std::fs::create_dir_all(inventory.parent().expect("its folder")).expect("its folder");
        let row = json!({"path_with_namespace": "acme/app", "forge": "github",
                         "web_url": "https://github.com/acme/app"});
        std::fs::write(inventory, json!({"repos": [row]}).to_string()).expect("the inventory");
        let forge = dir.path().join("forge");
        std::fs::create_dir(&forge).expect("the forge's folder");
        let fake = FakeForge::new(&std::fs::canonicalize(forge).expect("the forge's folder"));
        let over = Arc::new(OverTheFake(Arc::clone(&fake)));
        held.merge_holds()
            .forge_over_for_a_test(Arc::clone(&over) as Arc<_>);
        World {
            _planes: planes,
            held,
            host,
            fake,
            over,
            dir,
        }
    }

    /// A chat at rest on Claude Code: a task waits only on a harness that says what work of its own
    /// it leaves running (R-203).
    fn a_chat(&self) -> u32 {
        let chat = a_claude_chat_resting(&self.held, self.dir.path(), "claude one");
        a_turn(&self.held, chat);
        chat
    }

    /// A task of `asker`'s in a turn, on [`BRANCH`] of `app`, owing its report, its dispatch
    /// changed by `change` first.
    fn a_task(&self, asker: u32, change: impl FnOnce(&mut Opening)) -> u32 {
        let task = self.a_chat();
        self.held
            .chats()
            .handed_from_for_tests(task, owed_its_report_by(asker));
        self.dispatched_on_its_branch(asker, task, change);
        task
    }

    /// The record of `task`'s dispatch by `asker` on [`BRANCH`], changed by `change` first, and
    /// `task` in a turn.
    fn dispatched_on_its_branch(&self, asker: u32, task: u32, change: impl FnOnce(&mut Opening)) {
        dispatched_by(&self.held, asker, task, |opening| {
            opening.place.worktree = Some(Worktree {
                repo: "app".to_owned(),
                piece: "build-the-form".to_owned(),
                branch: Some(BRANCH.to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            });
            change(opening);
        });
        self.held
            .tasks()
            .ledger()
            .started(task, std::time::SystemTime::now());
        a_turn_begins(&self.held, task);
    }

    /// [`BRANCH`] has a commit on the forge.
    fn is_pushed(&self) {
        self.fake
            .push_from_elsewhere(BRANCH, "form.rs", "fn form() {}\n");
    }

    /// A request from [`BRANCH`] into `base` is opened: its number.
    fn opens_into(&self, base: &str) -> u64 {
        // A later request is the newer one by the forge's clock too.
        self.fake.clock().advance(std::time::Duration::from_secs(1));
        let body = json!({"head": BRANCH, "base": base, "title": "Build the form"});
        let (status, out) = self.over.ask("POST", PULLS, Some(&body));
        assert_eq!(status, 201, "{out}");
        let made: Value = serde_json::from_str(&out).expect("a request");
        let number = made["number"].as_u64().expect("its number");
        // The forge works out whether it merges after the first read of it.
        self.over.ask("GET", &format!("{PULLS}/{number}"), None);
        self.fake.clock().advance(std::time::Duration::from_secs(1));
        self.over.ask("GET", &format!("{PULLS}/{number}"), None);
        number
    }

    fn merges(&self, number: u64) {
        let url = format!("{PULLS}/{number}/merge");
        let (status, out) = self.over.ask("PUT", &url, Some(&json!({})));
        assert_eq!(status, 200, "{out}");
    }

    /// `task` reports `outcome`, as `purlis dispatch report` sends it.
    fn reports(&self, task: u32, outcome: Outcome) -> Answer {
        let id = PlaneId::for_tests(self.held.root());
        let tickets = purlis_core::hookwire::Tickets::default();
        let ask = |ask| crate::handoff::answer(&self.held, &id, &tickets, 1, ask, &|_| {});
        let Answer::Ticket { ticket } = ask(Ask::Ticket { chat: task }) else {
            panic!("a ticket")
        };
        let said = ask(Ask::Report(Box::new(ReportBack {
            chat: task,
            summary: "The form is built.".to_owned(),
            ticket,
            task: Some(TaskReport {
                outcome,
                changed: None,
            }),
        })));
        crate::dispatched::woke_later::settled();
        said
    }

    fn turn_ends(&self, task: u32) {
        its_turn_ends_with(&self.held, task, purlis_core::ownwork::Said::default());
    }

    fn owes(&self, task: u32) -> Option<Owed> {
        self.held.chats().handed_from(task).map(|from| from.report)
    }

    fn record(&self, task: u32) -> dispatchrecord::Record {
        let me = crate::dispatches::chat_ref(&self.held, task).expect("its chat");
        dispatchrecord::latest_for(self.held.root(), &me).expect("its record")
    }

    /// `task` ended at its report and never waited.
    fn ended_at_its_report(&self, task: u32) {
        assert_eq!(self.owes(task), Some(Owed::Sent));
        let record = self.record(task);
        assert!(!record.running(), "its dispatch ended");
        assert!(record.waits.is_none(), "{:?}", record.waits);
        assert!(
            self.held.tasks().ledger().ending(task),
            "its program is to end"
        );
    }

    /// `task` waits on request `number`, its dispatch still open.
    fn waits_on(&self, task: u32, number: u64) {
        assert_eq!(self.owes(task), Some(Owed::Waiting { request: number }));
        let record = self.record(task);
        assert!(record.running(), "its dispatch goes on");
        assert_eq!(record.waits.expect("it says so").request, number);
        assert!(!self.held.tasks().ledger().ending(task), "it does not end");
    }
}

/// R-083, R-199.
#[test]
fn a_done_report_with_an_open_request_starts_the_task_waiting_and_it_sleeps_as_its_turn_ends() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_task(asker, |_| {});
    world.is_pushed();
    let request = world.opens_into("main");

    let said = world.reports(task, Outcome::Done);

    assert!(matches!(said, Answer::Reported { .. }), "{said:?}");
    world.waits_on(task, request);
    world.turn_ends(task);
    assert!(sleeps(&world.host, &world.held, task), "it waits asleep");
    // A fix reaches it as the same chat.
    assert!(was_sent(&tells(&world.held, asker, task)));
    assert!(world.held.hibernated().woken_as(task).is_some());
}

/// R-200: the newest one answers for the branch.
#[test]
fn of_two_open_requests_from_its_branch_the_task_waits_on_the_newest() {
    let world = World::new();
    let task = world.a_task(world.a_chat(), |_| {});
    world.is_pushed();
    world
        .fake
        .push_from_elsewhere("next", "next.rs", "fn next() {}\n");
    let older = world.opens_into("main");
    let newest = world.opens_into("next");
    assert!(newest > older);

    world.reports(task, Outcome::Done);

    world.waits_on(task, newest);
}

/// R-200: a merged newest one ends it, though an older one is open.
#[test]
fn a_task_whose_newest_request_merged_ends_at_its_report_though_an_older_one_is_open() {
    let world = World::new();
    let task = world.a_task(world.a_chat(), |_| {});
    world
        .fake
        .push_from_elsewhere("next", "next.rs", "fn next() {}\n");
    world.is_pushed();
    world.opens_into("next");
    let newest = world.opens_into("main");
    world.merges(newest);

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
}

/// R-202: only a `done` report starts a wait, and one with no request starts none.
#[test]
fn a_task_with_no_request_ends_at_its_report_and_a_failed_or_blocked_one_never_waits() {
    let world = World::new();
    let asker = world.a_chat();
    let without = world.a_task(asker, |_| {});
    world.reports(without, Outcome::Done);
    world.ended_at_its_report(without);

    world.is_pushed();
    world.opens_into("main");
    let failed = world.a_task(asker, |_| {});
    world.reports(failed, Outcome::Failed);
    world.ended_at_its_report(failed);

    let blocked = world.a_task(asker, |_| {});
    world.reports(blocked, Outcome::Blocked);
    assert_eq!(world.owes(blocked), Some(Owed::Again));
    assert!(world.record(blocked).waits.is_none());
}

/// A forge that does not answer.
struct Silent;

impl purlis_core::forge::transport::Transport for Silent {
    fn send(
        &self,
        _: &purlis_core::forge::Forge,
        _: &purlis_core::forge::transport::Call,
    ) -> Result<purlis_core::forge::transport::Reply, purlis_core::forge::transport::NoAnswer> {
        Err(purlis_core::forge::transport::NoAnswer::Missing(
            "the forge did not answer".to_owned(),
        ))
    }

    fn check_auth(
        &self,
        _: &purlis_core::forge::Forge,
    ) -> Result<(), purlis_core::forge::ForgeError> {
        Ok(())
    }
}

/// R-201.
#[test]
fn a_task_whose_request_could_not_be_read_ends_at_its_report_and_writes_no_wait() {
    let world = World::new();
    let task = world.a_task(world.a_chat(), |_| {});
    world.is_pushed();
    world.opens_into("main");
    world
        .held
        .merge_holds()
        .forge_over_for_a_test(Arc::new(Silent));

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
}

/// R-085.
#[test]
fn the_seventeenth_task_of_a_lineage_ends_at_its_report_and_its_asking_chat_is_told_why() {
    let world = World::new();
    let asker = world.a_chat();
    for request in 100..116 {
        a_task_heard_at_rest(
            &world.held,
            world.dir.path(),
            asker,
            Owed::Waiting { request },
        );
    }
    let task = world.a_task(asker, |_| {});
    world.is_pushed();
    world.opens_into("main");

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
    let words = words_for(&world.held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(words[0].contains("16"), "{words:?}");
}

/// R-203, R-204.
#[test]
fn a_task_on_a_runner_ends_at_its_report_and_its_asking_chat_is_told_what_to_do_for_a_fix() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_task(asker, |_| {});
    world.is_pushed();
    let request = world.opens_into("main");
    world.host.runs_on_pool(task, "builds");

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
    let words = words_for(&world.held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    let why = format!(
        "can't wait on request {request}: it runs on a runner. For a fix round, dispatch a new \
         task on `{BRANCH}`, or tell the person."
    );
    assert!(words[0].contains(&why), "{words:?}");
}

/// R-203: Codex says nothing of the work it leaves running, so its task could be put to sleep over
/// it.
#[test]
fn a_task_on_a_harness_that_hides_its_own_work_ends_at_its_report_and_its_asking_chat_is_told() {
    let world = World::new();
    let asker = world.a_chat();
    let task = a_task_heard_at_rest(&world.held, world.dir.path(), asker, Owed::Due);
    world.dispatched_on_its_branch(asker, task, |_| {});
    world.is_pushed();
    world.opens_into("main");

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
    let words = words_for(&world.held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(
        words[0].contains("its harness doesn't say what work it leaves running"),
        "{words:?}"
    );
}

/// R-203: found out only as it comes to rest.
#[test]
fn a_waiting_task_that_could_not_be_put_to_sleep_ends_and_its_asking_chat_is_told_why() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_task(asker, |_| {});
    world.is_pushed();
    let request = world.opens_into("main");
    world.host.hibernates_not(task, Some("the host said no"));
    world.reports(task, Outcome::Done);
    world.waits_on(task, request);

    world.turn_ends(task);

    let words = words_for(&world.held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(
        words[0].contains(&format!("can't wait on request {request}: ")),
        "{words:?}"
    );
    assert!(words[0].contains("the host said no"), "{words:?}");
    assert!(world.held.chats().recorded_chat(task).is_none(), "it ended");
}

/// R-203 (#11136): one that waits already is not put to sleep over work it may have left running.
#[test]
fn a_waiting_task_on_a_harness_that_hides_its_own_work_ends_at_rest_and_is_never_put_to_sleep() {
    let world = World::new();
    let asker = world.a_chat();
    let task = a_task_heard_at_rest(&world.held, world.dir.path(), asker, Owed::Due);
    world.dispatched_on_its_branch(asker, task, |_| {});
    let record = world.record(task).id;
    assert!(dispatchrecord::starts_waiting(world.held.root(), &record, 12).expect("written"));
    world.held.chats().owes(task, Owed::Waiting { request: 12 });

    world.turn_ends(task);

    assert!(
        !world.host.hibernated().contains(&task),
        "it was put to sleep"
    );
    assert!(world.held.chats().recorded_chat(task).is_none(), "it ended");
    let words = words_for(&world.held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    let why = format!(
        "can't wait on request 12: its harness doesn't say what work it leaves running. For a fix \
         round, dispatch a new task on `{BRANCH}`, or tell the person."
    );
    assert!(words[0].contains(&why), "{words:?}");
}

/// R-090, D7.1.
#[test]
fn a_task_with_no_open_chat_that_may_wake_it_ends_at_its_report() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_task(asker, |_| {});
    world.is_pushed();
    world.opens_into("main");
    world.held.close_chat(asker).expect("it closes");

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
}

/// R-263: the chat above its asking chat is open, and is another persona's.
#[test]
fn another_personas_task_whose_asking_chat_has_ended_ends_at_its_report() {
    let world = World::new();
    let top = world.a_chat();
    let asker = super::wake_rights::a_working_task(&world.held, world.dir.path(), top);
    let task = world.a_task(asker, |opening| {
        opening.persona = Some("devops".to_owned());
        opening.worker.chat.persona = Some("devops".to_owned());
    });
    world.is_pushed();
    world.opens_into("main");
    world.held.close_chat(asker).expect("it closes");

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
}

/// R-152: each fix is reported `done` and the task waits on, whatever its reports say.
#[test]
fn a_waiting_task_told_of_three_fixes_ends_only_as_its_request_merges() {
    use crate::requestends::{OfAProject, Waiting as _, Waits};
    let world = World::new();
    let asker = world.a_chat();
    let mut task = world.a_task(asker, |_| {});
    let id = world.held.chats().id_of(task);
    world.is_pushed();
    let request = world.opens_into("main");
    world.reports(task, Outcome::Done);
    world.turn_ends(task);

    for round in 1..=3 {
        assert!(was_sent(&tells(&world.held, asker, task)), "round {round}");
        task = world.held.hibernated().woken_as(task).expect("it is awake");
        heard_from_the_woken_run(&world.held, task);
        assert_eq!(world.held.chats().id_of(task), id, "the same chat");
        if round < 3 {
            a_turn_begins(&world.held, task);
            world.reports(task, Outcome::Done);
            world.waits_on(task, request);
            world.turn_ends(task);
            assert!(sleeps(&world.host, &world.held, task), "round {round}");
        }
    }
    world.waits_on(task, request);

    world.merges(request);
    let one = Waits {
        ws: "alpha".to_owned(),
        repo: "app".to_owned(),
        task,
        request,
    };
    OfAProject(Arc::downgrade(&world.held)).ended(
        &one,
        "acme/app",
        purlis_core::requestended::How::Merged,
    );
    crate::dispatched::woke_later::settled();
    let me = purlis_core::dispatchrecord::ChatRef {
        id,
        ..Default::default()
    };
    let record = dispatchrecord::latest_for(world.held.root(), &me).expect("its record");
    assert!(!record.running(), "it ended with its request");
}

/// A forge that answers once the test lets it.
struct Late(Mutex<std::sync::mpsc::Receiver<()>>);

impl purlis_core::forge::transport::Transport for Late {
    fn send(
        &self,
        forge: &purlis_core::forge::Forge,
        call: &purlis_core::forge::transport::Call,
    ) -> Result<purlis_core::forge::transport::Reply, purlis_core::forge::transport::NoAnswer> {
        let _ = self.0.lock().expect("held").recv();
        Silent.send(forge, call)
    }

    fn check_auth(
        &self,
        _: &purlis_core::forge::Forge,
    ) -> Result<(), purlis_core::forge::ForgeError> {
        Ok(())
    }
}

/// R-201, late: the report is answered, and the task ends at it.
#[test]
fn a_task_whose_request_is_not_read_in_time_ends_at_its_report_and_writes_no_wait() {
    let world = World::new();
    let task = world.a_task(world.a_chat(), |_| {});
    let (answers, late) = std::sync::mpsc::channel();
    world
        .held
        .merge_holds()
        .forge_over_for_a_test(Arc::new(Late(Mutex::new(late))));
    world
        .held
        .tasks()
        .start_read_has(std::time::Duration::from_millis(50));

    let said = world.reports(task, Outcome::Done);

    assert!(matches!(said, Answer::Finished { .. }), "{said:?}");
    world.ended_at_its_report(task);
    drop(answers);
}

impl World {
    /// `task`'s request ended as `how`, as the merge watch's reader tells it.
    fn request_ended(&self, task: u32, request: u64, how: purlis_core::requestended::How) {
        use crate::requestends::{OfAProject, Waiting as _, Waits};
        let one = Waits {
            ws: "alpha".to_owned(),
            repo: "app".to_owned(),
            task,
            request,
        };
        OfAProject(Arc::downgrade(&self.held)).ended(&one, "acme/app", how);
    }

    /// A task of a new chat's in a turn, waiting on its open request: both, and the request.
    fn a_waiting_task(&self) -> (u32, u32, u64) {
        let asker = self.a_chat();
        let task = self.a_task(asker, |_| {});
        self.is_pushed();
        let request = self.opens_into("main");
        self.reports(task, Outcome::Done);
        self.waits_on(task, request);
        (asker, task, request)
    }
}

/// #10843's review: ended in its turn, it may still send that turn's report, and ends once.
#[test]
fn a_task_whose_request_merged_in_its_turn_does_not_wait_again_at_a_second_done_report() {
    let world = World::new();
    let (asker, task, request) = world.a_waiting_task();
    world.request_ended(task, request, purlis_core::requestended::How::Merged);
    assert_eq!(world.owes(task), Some(Owed::Again), "precondition");
    // The forge would still answer an open request.

    world.reports(task, Outcome::Done);

    assert_eq!(world.owes(task), Some(Owed::Sent));
    assert!(!world.record(task).running());
    let words = words_for(&world.held, asker);
    assert_eq!(words.len(), 1, "told of the end once: {words:?}");
}

/// #10843's review: a tell in the moment between the end of its request and its close.
#[test]
fn a_task_whose_request_ended_takes_no_tell_before_it_closes() {
    let world = World::new();
    let (asker, task, request) = world.a_waiting_task();
    world.request_ended(task, request, purlis_core::requestended::How::Merged);

    let said = tells(&world.held, asker, task);

    let Answer::No { why } = said else {
        panic!("refused, not {said:?}")
    };
    assert!(why.contains("Dispatch a new task"), "{why}");
}

/// #10879's review: what the asking chat is told is how the request ended, never that it is open.
#[test]
fn a_task_closed_by_a_stop_its_request_merged_in_is_said_to_have_ended_with_it() {
    let world = World::new();
    let (asker, task, request) = world.a_waiting_task();
    let me = crate::dispatches::chat_ref(&world.held, task).expect("its chat");
    let way = crate::stopping::Way::Now;
    let acts = crate::stopping::record_in_a_test(&world.held, task, way, false, || ());
    assert!(world.held.stopping().is_stopping(task), "precondition");

    world.request_ended(task, request, purlis_core::requestended::How::Merged);
    crate::stopping::carry_out_in_a_test(&world.held, acts.expect("pressed"));
    crate::dispatched::woke_later::settled();

    assert!(world.held.chats().recorded_chat(task).is_none());
    let words = words_for(&world.held, asker);
    assert!(
        words
            .iter()
            .any(|one| one.contains(&format!("request {request} of `acme/app` merged"))),
        "{words:?}"
    );
    assert!(
        !words.iter().any(|one| one.contains("still open")),
        "{words:?}"
    );
    let record = dispatchrecord::latest_for(world.held.root(), &me).expect("its record");
    assert!(record.waits.expect("it waited").request_ended);
}

/// #10983's review: its close is the person's.
#[test]
fn a_waiting_task_that_is_smart_closed_ends_its_wait_and_its_asking_chat_is_told_once() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_task(asker, |_| {});
    world.is_pushed();
    let request = world.opens_into("main");
    world.reports(task, Outcome::Done);
    // Its own work is out, so it waits awake.
    let shell = purlis_core::ownwork::Said {
        shells: 1,
        ..Default::default()
    };
    its_turn_ends_with(&world.held, task, shell);
    assert!(!sleeps(&world.host, &world.held, task), "precondition");
    let me = crate::dispatches::chat_ref(&world.held, task).expect("its chat");
    crate::smartclose::begin(&world.held, task).expect("smart close begins");

    let saved = purlis_core::hookwire::SessionSaved {
        chat: task,
        session_saved: PathBuf::from("/plane/workspaces/alpha/sessions/record.md"),
    };
    crate::smartclose::saved(&world.held, &saved);

    assert!(becomes(|| world.held.chats().recorded_chat(task).is_none()));
    assert!(becomes(|| !words_for(&world.held, asker).is_empty()));
    let words = words_for(&world.held, asker);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(words[0].contains("the person closed"), "{words:?}");
    assert!(words[0].contains(&format!("equest {request}")), "{words:?}");
    let record = dispatchrecord::latest_for(world.held.root(), &me).expect("its record");
    assert!(!record.running());
}

/// #11059: a blocked report is no last word, so the `done` one after it starts the wait.
#[test]
fn a_task_that_reported_blocked_and_then_done_with_an_open_request_waits_on_it() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_task(asker, |_| {});
    world.reports(task, Outcome::Blocked);
    world.turn_ends(task);
    assert_eq!(world.owes(task), Some(Owed::Again), "precondition");
    a_turn_begins(&world.held, task);
    world.is_pushed();
    let request = world.opens_into("main");

    world.reports(task, Outcome::Done);

    world.waits_on(task, request);
    let outcomes = |record: &dispatchrecord::Record| {
        let earlier = record.earlier.iter().map(|one| one.report.outcome);
        earlier.collect::<Vec<_>>()
    };
    use dispatchrecord::Outcome as Recorded;
    assert_eq!(
        outcomes(&world.record(task)),
        [Recorded::Blocked, Recorded::Done]
    );
    world.turn_ends(task);
    assert!(sleeps(&world.host, &world.held, task), "it waits asleep");

    let me = crate::dispatches::chat_ref(&world.held, task).expect("its chat");
    world.request_ended(task, request, purlis_core::requestended::How::Merged);
    crate::dispatched::woke_later::settled();
    let record = dispatchrecord::latest_for(world.held.root(), &me).expect("its record");
    assert!(!record.running(), "it ended with its request");
    assert_eq!(outcomes(&record), [Recorded::Blocked]);
    assert_eq!(record.report.expect("its last").outcome, Recorded::Done);
}

/// R-202 as amended by #11059: with no request to wait on, it ends as it did.
#[test]
fn a_task_that_reported_blocked_and_then_done_with_no_open_request_ends_at_that_report() {
    let world = World::new();
    let task = world.a_task(world.a_chat(), |_| {});
    world.reports(task, Outcome::Blocked);

    world.reports(task, Outcome::Done);

    world.ended_at_its_report(task);
}

impl World {
    /// A task of `asker`'s that reported blocked and whose turn is over, its request open since.
    fn a_blocked_task(&self, asker: u32) -> u32 {
        let task = self.a_task(asker, |_| {});
        self.reports(task, Outcome::Blocked);
        self.turn_ends(task);
        assert_eq!(self.owes(task), Some(Owed::Again), "precondition");
        self.is_pushed();
        self.opens_into("main");
        task
    }

    /// `task`, which the person took over, reports `done`: it ends at that report and never waits,
    /// and its chat stays open, as it is theirs.
    fn reports_done_and_stays_the_persons(&self, task: u32) {
        a_turn_begins(&self.held, task);
        self.reports(task, Outcome::Done);
        assert_eq!(self.owes(task), Some(Owed::Sent));
        let record = self.record(task);
        assert!(!record.running(), "its dispatch ended");
        assert!(record.waits.is_none(), "{:?}", record.waits);
        self.turn_ends(task);
        assert!(!sleeps(&self.host, &self.held, task), "it sleeps");
        assert!(self.held.chats().recorded_chat(task).is_some(), "it closed");
        assert!(!self.held.tasks().ledger().ending(task), "it is to end");
    }
}

/// #11132: the person is driving it.
#[test]
fn a_blocked_task_the_person_typed_in_never_waits_at_its_later_done_report() {
    let world = World::new();
    let task = world.a_blocked_task(world.a_chat());
    crate::dispatched::person_typed(&world.held, task, b"go on\r", Some(Some(5)));

    world.reports_done_and_stays_the_persons(task);
}

/// #11132: as [`a_blocked_task_the_person_typed_in_never_waits_at_its_later_done_report`], with no
/// key of theirs.
#[test]
fn a_blocked_task_the_person_stopped_and_resumed_never_waits_at_its_later_done_report() {
    let world = World::new();
    let task = world.a_blocked_task(world.a_chat());
    let id = world.held.chats().id_of(task);
    let way = crate::stopping::Way::Now;
    let acts = crate::stopping::record_in_a_test(&world.held, task, way, false, || ());
    crate::stopping::carry_out_in_a_test(&world.held, acts.expect("pressed"));
    crate::dispatched::woke_later::settled();
    assert!(world.held.chats().recorded_chat(task).is_none(), "stopped");

    let resumed = crate::resumed_ended(&world.held, task, STARTING).expect("it is resumed");

    let task = resumed.session;
    assert_eq!(world.held.chats().id_of(task), id, "the same chat");
    assert_eq!(world.owes(task), Some(Owed::Again), "precondition");
    heard_from_the_woken_run(&world.held, task);
    world.reports_done_and_stays_the_persons(task);
}

impl World {
    /// `task`, which waits on `request`, was not put to sleep as it came to rest: it ended, and its
    /// asking chat was told `why` and what to do for a fix.
    fn ended_unslept(&self, asker: u32, task: u32, request: u64, why: &str) {
        assert!(
            !self.host.hibernated().contains(&task),
            "it was put to sleep"
        );
        assert!(self.held.chats().recorded_chat(task).is_none(), "it ended");
        let words = words_for(&self.held, asker);
        assert_eq!(words.len(), 1, "{words:?}");
        let why = format!(
            "can't wait on request {request}: {why}. For a fix round, dispatch a new task on \
             `{BRANCH}`, or tell the person."
        );
        assert!(words[0].contains(&why), "{words:?}");
    }

    /// A task of `asker`'s on Codex, which says nothing of the work it leaves running, waiting on
    /// request 12 in a turn.
    fn a_codex_task_waiting(&self, asker: u32) -> u32 {
        let task = a_task_heard_at_rest(&self.held, self.dir.path(), asker, Owed::Due);
        self.dispatched_on_its_branch(asker, task, |_| {});
        let record = self.record(task).id;
        assert!(dispatchrecord::starts_waiting(self.held.root(), &record, 12).expect("written"));
        self.held.chats().owes(task, Owed::Waiting { request: 12 });
        task
    }
}

/// R-204 (#11132): one that waits already, on a runner since.
#[test]
fn a_waiting_task_on_a_runner_ends_at_rest_and_its_asking_chat_is_told_why() {
    let world = World::new();
    let (asker, task, request) = world.a_waiting_task();
    world.host.runs_on_pool(task, "builds");

    world.turn_ends(task);

    world.ended_unslept(asker, task, request, "it runs on a runner");
}

/// R-203 (#11132): one that waits already, whose conversation is not known any more.
#[test]
fn a_waiting_task_that_cannot_be_resumed_ends_at_rest_and_its_asking_chat_is_told_why() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_task_no_harness_resumes(asker);

    world.turn_ends(task);

    let why = "its harness can't pick its conversation up again";
    world.ended_unslept(asker, task, 12, why);
}

/// #11132: a lasting reason ends no task under work of its own.
#[test]
fn a_waiting_task_that_can_never_sleep_waits_awake_while_work_of_its_own_is_out() {
    let world = World::new();
    let (asker, task, _) = world.a_waiting_task();
    world.host.runs_on_pool(task, "builds");
    let shell = purlis_core::ownwork::Said {
        shells: 1,
        ..Default::default()
    };

    its_turn_ends_with(&world.held, task, shell);

    assert!(world.held.chats().recorded_chat(task).is_some(), "it ended");
    assert_eq!(words_for(&world.held, asker), [""; 0]);
}

/// #11132: what lets it stay awake clears just before the act reads its facts.
#[test]
fn a_waiting_task_that_hides_its_own_work_is_not_put_to_sleep_as_what_held_it_awake_clears() {
    let world = World::new();
    let asker = world.a_chat();
    let task = world.a_codex_task_waiting(asker);
    // A line of purlis's is about to start a turn of it.
    let now = world.held.looked_now();
    world.held.lines_typed().typed(task, now);
    let gate = crate::planes::tests_pause::hold_a_hibernation_before_it_reads(world.held.root());

    let ended = purlis_core::state::Event::Stop;
    heard(&world.held, task, ended, Default::default());
    gate.reached();
    world.held.lines_typed().forget(task);
    gate.open();
    crate::dispatched::woke_later::settled();

    let why = "its harness doesn't say what work it leaves running";
    world.ended_unslept(asker, task, 12, why);
}

impl World {
    /// A task of `asker`'s waiting on request 12 in a turn, on a program purlis knows no harness of.
    fn a_task_no_harness_resumes(&self, asker: u32) -> u32 {
        let mut chat = one_chat_on("/bin/cat").chats.remove(0);
        chat.cwd = Some(self.dir.path().join("plane/workspaces/alpha"));
        let started = self.held.chats().start(&chat, STARTING);
        let task = started.expect("the host starts it");
        let owes = HandedFrom {
            report: Owed::Waiting { request: 12 },
            ..owed_its_report_by(asker)
        };
        self.held.chats().handed_from_for_tests(task, owes);
        self.dispatched_on_its_branch(asker, task, |_| {});
        let record = self.record(task).id;
        assert!(dispatchrecord::starts_waiting(self.held.root(), &record, 12).expect("written"));
        let facts = crate::hibernation::facts_of(&self.held, task, false);
        assert!(!facts.resumes_by_id, "precondition");
        task
    }
}
