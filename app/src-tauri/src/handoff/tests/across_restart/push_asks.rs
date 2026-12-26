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
            Arc::new(move |_, update| updates.lock().unwrap().push(update))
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
    let store = first.store();
    first.held.chats().end_all();
    let host = Pretend::default();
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
fn a_push_ask_lost_with_a_chat_the_person_started_is_one_doctor_update() {
    let first = a_first_launch();
    pushes(&first.held, first.steward, "theirs");
    let mut at_quit = quits(&first.held);
    at_quit.chats.clear();

    let next = relaunches(first, &at_quit);

    let updates = next.updates.lock().unwrap();
    assert_eq!(updates.len(), 1, "{updates:?}");
    assert_eq!(updates[0].kind, Kind::Doctor);
    assert!(
        updates[0].says.starts_with("push ask lost: ")
            && updates[0].says.contains("push theirs in acme/app"),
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
