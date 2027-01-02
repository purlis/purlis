// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The asks to let a chat push a branch, across a restart and a chat's end (#10507): as the app
//! keeps them, over the launch's own path.

use purlis_core::askoutcome::Outcome;
use purlis_core::forge::proxy::{BranchAsk as _, ChatId, NotYours};
use purlis_core::inboxupdates::{Kind, Update};
use purlis_core::pushasks::Store;
use purlis_core::windowonly::{self, Control, PushAsks};

use super::*;

/// The Updates the app kept.
type Updates = Arc<Mutex<Vec<Update>>>;

/// An app on `host` that keeps its push asks in `store`.
fn planes_keeping(host: &Pretend, store: &Store) -> (Planes, Updates) {
    let updates = Updates::default();
    let planes = planes_on(host)
        .keeping_push_asks(Some(store.clone()))
        .telling_question_updates({
            let updates = Arc::clone(&updates);
            Arc::new(move |_, update| {
                updates.lock().unwrap().push(update);
                true
            })
        });
    (planes, updates)
}

/// The app's first launch of a project, with a steward chat the person started.
struct First {
    plane: Plane,
    dir: tempfile::TempDir,
    host: Pretend,
    planes: Planes,
    updates: Updates,
    id: PlaneId,
    held: Arc<Held>,
    steward: u32,
}

impl First {
    fn store(&self) -> Store {
        Store::at(self.dir.path().join("push-asks"))
    }
}

fn a_first_launch() -> First {
    let plane = a_plane_with_personas();
    let dir = tempfile::tempdir().expect("a data home");
    let host = Pretend::default();
    let (planes, updates) = planes_keeping(&host, &Store::at(dir.path().join("push-asks")));
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    held.reopen(A_SIZE, Ok(Record::default()), Choice::ReopenAll);
    let alpha = held.root().join("workspaces").join("alpha");
    let steward = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    First {
        plane,
        dir,
        host,
        planes,
        updates,
        id,
        held,
        steward,
    }
}

/// What a quit and the next launch leave.
struct Next {
    plane: Plane,
    dir: tempfile::TempDir,
    host: Pretend,
    planes: Planes,
    updates: Updates,
    held: Arc<Held>,
}

/// The app quits, its chats ended, and the next launch puts `at_quit` back.
fn relaunches(first: First, at_quit: &Record) -> Next {
    relaunches_on(Pretend::default(), first, at_quit)
}

/// [`relaunches`], the next launch's chats started on `host`.
fn relaunches_on(host: Pretend, first: First, at_quit: &Record) -> Next {
    let store = first.store();
    first.held.chats().end_all();
    let (planes, updates) = planes_keeping(&host, &store);
    let (_, held, _) = reopens(
        &first.plane,
        (first.host, first.planes, first.held),
        &planes,
        Ok(at_quit.clone()),
        Choice::ReopenAll,
    );
    Next {
        plane: first.plane,
        dir: first.dir,
        host,
        planes,
        updates,
        held,
    }
}

fn control(held: &Held, chat: u32, branch: &str) -> Control {
    Control::LetChatPush {
        chat: held.chats().id_of(chat).expect("its lasting id"),
        host: "github.com".to_owned(),
        repo: "acme/app".to_owned(),
        repo_id: 41,
        branch: branch.to_owned(),
    }
}

/// Chat `chat` pushes `branch`, which it has no record of: the ask is raised as its route does.
fn pushes(held: &Held, chat: u32, branch: &str) {
    let id = held.chats().id_of(chat).expect("its lasting id");
    PushAsks {
        root: held.root().to_path_buf(),
        chat: id.clone(),
        session: Box::new(move || Some(chat)),
        owner_of: Box::new(|_, _, _| None),
        given_away: Box::new(|_| None),
    }
    .ask(
        &ChatId::new(&id),
        &[NotYours {
            host: "github.com".to_owned(),
            repo: "acme/app".to_owned(),
            repo_id: 41,
            branch: branch.to_owned(),
        }],
    )
    .expect("the ask is raised");
}

/// The push asks the window lists, each its chat's session and its control.
fn listed(held: &Held) -> Vec<(u32, Control)> {
    windowonly::every(held.root())
        .into_iter()
        .map(|one| (one.session, one.control))
        .collect()
}

/// What chat `chat`'s next turn is told of asks, in the words it reads.
fn told(held: &Held, chat: u32) -> Vec<String> {
    held.tasks()
        .ledger()
        .talk
        .from_person(chat)
        .into_iter()
        .filter_map(|said| match said {
            purlis_core::dispatchtalk::PersonSaid::Asked { outcome, .. } => {
                Some(Outcome::line(&outcome))
            }
            _ => None,
        })
        .collect()
}

const TASKS_ASK_IS_LOST: &str =
    "⬢ purlis: task `check prod` pushing to branch `theirs` in `acme/app` — Lost: ";

/// R-274, R-250: raised, all chats ended, reopened, the ask is still listed.
#[test]
fn a_push_ask_and_a_keep_blocked_are_there_after_every_chat_ended_and_the_project_reopened() {
    let first = a_first_launch();
    let steward = first.steward;
    pushes(&first.held, steward, "no");
    let no = control(&first.held, steward, "no");
    windowonly::keep_push_blocked(first.held.root(), steward, &no).expect("it waits");
    pushes(&first.held, steward, "theirs");
    let theirs = control(&first.held, steward, "theirs");
    let id = first.held.chats().id_of(steward).expect("its id");
    let at_quit = quits(&first.held);

    let next = relaunches(first, &at_quit);

    let back = next.held.chats().session_of_id(&id).expect("it is back");
    assert_eq!(listed(&next.held), [(back, theirs)]);
    assert!(windowonly::is_kept_blocked(next.held.root(), back, &no));
    assert!(told(&next.held, back).is_empty(), "nothing was lost");
    assert!(next.updates.lock().unwrap().is_empty());
}

/// R-124.
#[test]
fn a_push_ask_whose_task_did_not_come_back_is_dropped_and_its_asking_chat_told_once() {
    let first = a_first_launch();
    let steward = first.steward;
    let task = a_task_of(&first.held, &first.id, steward, "check prod");
    pushes(&first.held, task, "theirs");
    let mut at_quit = quits(&first.held);
    at_quit.chats.retain(|chat| chat.number != Some(task));

    let next = relaunches(first, &at_quit);

    assert!(listed(&next.held).is_empty());
    let said = told(&next.held, steward);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with(TASKS_ASK_IS_LOST), "{said:?}");
    assert!(next.updates.lock().unwrap().is_empty());

    // And no later launch says it again.
    let host = Pretend::default();
    let (planes, _) = planes_keeping(&host, &Store::at(next.dir.path().join("push-asks")));
    next.held.chats().end_all();
    let (_, held, _) = reopens(
        &next.plane,
        (next.host, next.planes, next.held),
        &planes,
        Ok(at_quit),
        Choice::ReopenAll,
    );
    assert!(told(&held, steward).is_empty());
}

/// A chat the person started has no asking chat: they get the Update themselves.
#[test]
fn a_push_ask_lost_with_a_chat_the_person_started_is_one_question_closed_update() {
    let first = a_first_launch();
    pushes(&first.held, first.steward, "theirs");
    let mut at_quit = quits(&first.held);
    at_quit.chats.clear();

    let next = relaunches(first, &at_quit);

    let updates = next.updates.lock().unwrap();
    assert_eq!(updates.len(), 1, "{updates:?}");
    // Not `Doctor`: the window leaves that kind out of Updates (#5645, #10936).
    assert_eq!(updates[0].kind, Kind::QuestionClosed);
    assert!(
        updates[0].says.starts_with("push ask lost: ")
            && updates[0].says.contains("push `theirs` in `acme/app`"),
        "{updates:?}"
    );
}

/// R-249.
#[test]
fn a_push_asks_file_that_does_not_read_is_told_to_each_open_chat_at_launch() {
    let first = a_first_launch();
    let steward = first.steward;
    let alpha = first.held.root().join("workspaces").join("alpha");
    let other = a_chat_as(&first.held, &first.plane.root, Some("devops"), &alpha);
    let file = first.store().file(first.held.root());
    std::fs::create_dir_all(file.parent().expect("its folder")).expect("made");
    std::fs::write(&file, "not json").expect("written");
    let at_quit = quits(&first.held);

    let next = relaunches(first, &at_quit);

    for chat in [steward, other] {
        let said = told(&next.held, chat);
        assert_eq!(said.len(), 1, "chat {chat}: {said:?}");
        assert!(
            said[0].contains(&format!("`{}`", file.display())) && said[0].contains("Not read"),
            "chat {chat}: {said:?}"
        );
    }

    // And no later launch says it again, though no ask was raised since (#10508).
    let host = Pretend::default();
    let (planes, _) = planes_keeping(&host, &Store::at(next.dir.path().join("push-asks")));
    next.held.chats().end_all();
    let (_, held, _) = reopens(
        &next.plane,
        (next.host, next.planes, next.held),
        &planes,
        Ok(at_quit),
        Choice::ReopenAll,
    );
    for chat in [steward, other] {
        assert!(told(&held, chat).is_empty(), "chat {chat}");
    }
}

/// The chat's real end takes its asks with it, and its asking chat hears of it.
#[test]
fn a_push_ask_of_a_task_that_ends_is_told_to_its_asking_chat() {
    let first = a_first_launch();
    let task = a_task_of(&first.held, &first.id, first.steward, "check prod");
    pushes(&first.held, task, "theirs");

    closes(&first.held, task).expect("it closes");

    assert!(listed(&first.held).is_empty());
    let said = told(&first.held, first.steward);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with(TASKS_ASK_IS_LOST), "{said:?}");
    assert!(first.updates.lock().unwrap().is_empty());
}

/// A restart in place is no end: the ask goes on under the chat's new number.
#[test]
fn a_push_ask_follows_its_chat_started_again_in_its_place() {
    let first = a_first_launch();
    let steward = first.steward;
    pushes(&first.held, steward, "theirs");
    let theirs = control(&first.held, steward, "theirs");
    let alpha = first.held.root().join("workspaces").join("alpha");
    let started = a_chat_as(&first.held, &first.plane.root, Some("steward"), &alpha);

    first.held.in_its_place_in_a_test(steward, started);

    assert_eq!(listed(&first.held), [(started, theirs)]);
    assert!(first.updates.lock().unwrap().is_empty(), "nothing was lost");
}

/// What a chat is told of its push of `theirs` that nobody answered.
const NOBODY_ANSWERED: &str =
    "⬢ purlis: pushing to branch `theirs` in `acme/app` — Nobody answered in time, ";

/// R-123: the window's list of asks ends one that waited 4 hours, a relaunch included.
#[test]
fn a_push_ask_that_waited_four_hours_is_not_listed_and_its_chat_is_told_once() {
    let first = a_first_launch();
    let steward = first.steward;
    pushes(&first.held, steward, "theirs");
    // As it is kept 4 hours after it was raised.
    let store = first.store();
    let mut kept = store.read(first.held.root()).expect("it reads");
    kept.waiting[0].since -= 14_400;
    store.write(first.held.root(), &kept).expect("written");
    let id = first.held.chats().id_of(steward).expect("its id");
    let at_quit = quits(&first.held);

    let next = relaunches(first, &at_quit);
    let back = next.held.chats().session_of_id(&id).expect("it is back");

    for _ in 0..2 {
        let asks = crate::asking::every_ask(&next.held).asks;
        assert!(
            !asks
                .iter()
                .any(|ask| ask.source == crate::asking::AskSource::LetChatPush),
            "{asks:?}"
        );
    }
    let said = told(&next.held, back);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with(NOBODY_ANSWERED), "{said:?}");
}

/// D9.3: nothing else waits, so the ask alone starts the merge watch, raised or put back.
#[test]
fn the_merge_watch_runs_from_the_moment_a_push_ask_waits() {
    let first = a_first_launch();
    assert!(
        !first.held.merge_holds().watched_in_a_test(),
        "precondition"
    );
    pushes(&first.held, first.steward, "theirs");
    assert!(first.held.merge_holds().watched_in_a_test(), "raised");
    let at_quit = quits(&first.held);

    let next = relaunches(first, &at_quit);

    assert!(next.held.merge_holds().watched_in_a_test(), "put back");
}

/// Why the next launch could not start a chat.
const NO_PROGRAM: &str = "its program is not there";

/// R-250: the chat waits to start under the same id, so it is not gone.
#[test]
fn a_chat_the_launch_could_not_start_has_its_push_ask_and_keep_blocked_when_it_does() {
    let first = a_first_launch();
    let steward = first.steward;
    pushes(&first.held, steward, "no");
    let no = control(&first.held, steward, "no");
    windowonly::keep_push_blocked(first.held.root(), steward, &no).expect("it waits");
    pushes(&first.held, steward, "theirs");
    let theirs = control(&first.held, steward, "theirs");
    let id = first.held.chats().id_of(steward).expect("its id");
    let at_quit = quits(&first.held);
    let host = Pretend::default();
    host.refuses_number(steward, NO_PROGRAM);

    let next = relaunches_on(host, first, &at_quit);
    assert_eq!(next.held.chats().would_not_start().len(), 1, "precondition");
    assert!(listed(&next.held).is_empty());
    assert!(next.updates.lock().unwrap().is_empty(), "nothing was lost");

    next.host.stops_refusing(steward);
    let back = crate::restored::retrying(&next.held, &id, || next.held.chats().retry(&id, A_SIZE))
        .expect("it starts");

    assert_eq!(listed(&next.held), [(back, theirs)]);
    assert!(windowonly::is_kept_blocked(next.held.root(), back, &no));
    assert!(told(&next.held, back).is_empty(), "nothing was lost");
    assert!(next.updates.lock().unwrap().is_empty());
}

/// The person lets go of a task that could not be started, with Forget or End task: its push ask
/// goes with it, and its asking chat hears of it once.
#[test]
fn a_push_ask_of_a_task_let_go_of_before_it_started_is_told_to_its_asking_chat() {
    for forget in [true, false] {
        let first = a_first_launch();
        let steward = first.steward;
        let task = a_task_of(&first.held, &first.id, steward, "check prod");
        pushes(&first.held, task, "theirs");
        let id = first.held.chats().id_of(task).expect("its id");
        let at_quit = quits(&first.held);
        let host = Pretend::default();
        host.refuses_number(task, NO_PROGRAM);
        let next = relaunches_on(host, first, &at_quit);
        assert!(told(&next.held, steward).is_empty(), "it is not lost yet");

        if forget {
            crate::restored::forgetting(&next.held, &id, || next.held.chats().forget(&id))
                .expect("forgotten");
        } else {
            crate::unstarted::end(&next.held, &id).expect("ended");
        }

        let said = told(&next.held, steward);
        assert_eq!(said.len(), 1, "forget {forget}: {said:?}");
        assert!(said[0].starts_with(TASKS_ASK_IS_LOST), "{said:?}");
        assert!(next.updates.lock().unwrap().is_empty());
    }
}

/// A chat ended because it could not be started again in place is kept among those waiting to
/// start (`Chats::keep_aside`), and so are its asks.
#[test]
fn a_push_ask_of_a_chat_kept_aside_as_it_ends_waits_for_its_next_start() {
    let first = a_first_launch();
    let steward = first.steward;
    pushes(&first.held, steward, "theirs");
    let theirs = control(&first.held, steward, "theirs");
    let id = first.held.chats().id_of(steward).expect("its id");

    first.held.chats().keep_aside(steward, NO_PROGRAM);
    closes(&first.held, steward).expect("it closes");
    assert!(listed(&first.held).is_empty());
    assert!(first.updates.lock().unwrap().is_empty(), "nothing was lost");

    let back =
        crate::restored::retrying(&first.held, &id, || first.held.chats().retry(&id, A_SIZE))
            .expect("it starts");
    assert_eq!(listed(&first.held), [(back, theirs)]);
}
