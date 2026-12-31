// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A dispatch whose start takes a while is answered in seconds, and its chat is told the rest
//! (#10245): the number its task will run under, then that it started, or why it did not.
//!
//! Against the app's own records and real git, on a pretend session host that a test can have
//! hold a start, as a busy runner does.

use std::time::Duration;

use purlis_core::dispatched::{Answered, Asked, Waited, What};
use purlis_core::handback::{Answered as Told, Handback};

use super::*;
use crate::handoff::behind::answering_within;

/// A start token, as the command makes one.
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

/// A steward chat standing in a clone, on a host that holds every start from now on, and the
/// chats the window was told of.
struct Slow {
    _plane: Plane,
    host: Pretend,
    _planes: Planes,
    id: PlaneId,
    held: Arc<Held>,
    clone: PathBuf,
    steward: u32,
    arrived: Arc<Mutex<Vec<u32>>>,
}

fn a_steward_whose_host_is_slow() -> Slow {
    slow_for(|_, _, steward| steward)
}

/// [`a_steward_whose_host_is_slow`], where the chat that dispatches is the one `asker` answers,
/// from the steward, before the host is slow.
fn slow_for(asker: impl FnOnce(&Held, &PlaneId, u32) -> u32) -> Slow {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let arrived = Arc::<Mutex<Vec<u32>>>::default();
    let planes = planes_on(&host).telling_arrivals({
        let arrived = Arc::clone(&arrived);
        Arc::new(move |one| arrived.lock().unwrap().push(one.session))
    });
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let clone = a_clone(held.root());
    let steward = a_chat_as(&held, &plane.root, Some("steward"), &clone);
    let steward = asker(&held, &id, steward);
    // The launch has told what the last run lost, so what starts from now on is recorded.
    held.runner_dispatches().told_lost(|_| None);
    arrived.lock().unwrap().clear();
    host.holds_once_announced();
    answering_within(Duration::from_millis(50));
    Slow {
        _plane: plane,
        host,
        _planes: planes,
        id,
        held,
        clone,
        steward,
        arrived,
    }
}

impl Slow {
    /// The steward dispatches `check the queue` to a branch folder of its own, as its command
    /// does each time it is run.
    fn dispatches(&self) -> Answer {
        let tickets = Tickets::default();
        let spent = ticket(&self.held, &self.id, &tickets, self.steward);
        answer(
            &self.held,
            &self.id,
            &tickets,
            1,
            Ask::Dispatch(Box::new(DispatchAsk {
                runs_on: None,
                start: Some(TOKEN.to_owned()),
                chat: self.steward,
                to: None,
                name: "check the queue".to_owned(),
                brief: "# Check the queue\nSay how many are stuck.\n".to_owned(),
                profile: None,
                place: Some("worktree".to_owned()),
                ticket: spent,
                long: false,
            })),
            &nobody,
        )
    }

    /// The number of the task it dispatched, which is still being started.
    fn starting(&self) -> u32 {
        match self.dispatches() {
            Answer::Starting {
                chat,
                name,
                persona,
            } => {
                assert_eq!(name, "check the queue");
                assert_eq!(persona.as_deref(), Some("steward"));
                chat
            }
            other => panic!("still starting, not {other:?}"),
        }
    }

    fn asks(&self, what: What) -> Answered {
        let asked = Asked {
            chat: self.steward,
            what,
        };
        match crate::dispatched::answer(&self.held, &asked, 0) {
            Answer::Task(answered) => *answered,
            other => panic!("an answer on a task, not {other:?}"),
        }
    }

    /// What the steward's own list says task `chat` is doing.
    fn state_of(&self, chat: u32) -> Option<String> {
        let Answered::Listed { rows, .. } = self.asks(What::List) else {
            panic!("a list");
        };
        rows.into_iter()
            .find(|row| row.chat == chat)
            .map(|row| row.state)
    }

    /// The first word left for the steward that is not a stage of the start.
    fn last_word(&self) -> Handback {
        eventually(|| {
            told_on_its_next_turn(&self.held, self.steward)
                .into_iter()
                .find(|one| one.answered != Some(Told::Starting))
        })
        .expect("the asking chat is told how it ended")
    }

    /// The branch folders in the clone's folder for them.
    fn folders(&self) -> Vec<PathBuf> {
        let under = self.held.root().join("workspaces/alpha/.worktrees/api");
        std::fs::read_dir(under)
            .map(|all| all.flatten().map(|one| one.path()).collect())
            .unwrap_or_default()
    }

    /// The clone's branches.
    fn branches(&self) -> String {
        git(
            &self.clone,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
        )
        .trim()
        .to_owned()
    }
}

#[test]
fn a_start_that_takes_a_while_is_answered_with_its_task_and_the_chat_is_told_it_started() {
    let slow = a_steward_whose_host_is_slow();

    let task = slow.starting();

    // Listed as what it is, under the number the command said, and nothing is open yet.
    let state = slow.state_of(task).expect("its list has it");
    assert!(state.starts_with("being started"), "{state}");
    assert!(slow.arrived.lock().unwrap().is_empty());
    // Asked again while it starts, it is the same start.
    assert_eq!(slow.starting(), task);

    slow.host.lets_announced_go();

    assert_eq!(slow.last_word().answered, Some(Told::Started));
    assert_eq!(*slow.arrived.lock().unwrap(), [task], "the window is told");
    assert!(slow.held.chats().shown_name(task).is_some());
    // And asked again since, it is the task that start started.
    let Answer::Dispatched { chat, .. } = slow.dispatches() else {
        panic!("the task it started");
    };
    assert_eq!(chat, task);
    assert_eq!(slow.folders().len(), 1);
}

#[test]
fn a_start_that_fails_after_its_answer_takes_its_folder_back_and_the_chat_is_told_why() {
    let slow = a_steward_whose_host_is_slow();
    let task = slow.starting();
    eventually(|| (slow.folders().len() == 1).then_some(())).expect("its folder is cut");

    slow.host.refuses(Some("the runner has no room"));
    slow.host.lets_announced_go();

    let told = slow.last_word();
    assert!(
        told.summary.contains("the runner has no room"),
        "{}",
        told.summary
    );
    assert_eq!(slow.folders(), Vec::<PathBuf>::new(), "its folder is gone");
    assert_eq!(slow.branches(), "main", "and its branch");
    assert!(slow.arrived.lock().unwrap().is_empty());
    assert!(slow.held.chats().shown_name(task).is_none());

    // The same dispatch run again is decided afresh, never told it is starting.
    slow.host.refuses(None);
    answering_within(Duration::from_secs(120));
    let again = slow.dispatches();
    assert!(
        matches!(again, Answer::Dispatched { chat, .. } if chat != task),
        "{again:?}"
    );
}

#[test]
fn a_start_a_restart_cuts_off_as_it_cuts_its_folder_is_told_to_its_chat_as_lost() {
    a_restart_cuts_off_a_start(|_| {});
}

#[test]
fn a_start_a_restart_cuts_off_at_its_host_is_told_to_its_chat_as_lost() {
    a_restart_cuts_off_a_start(|slow| {
        eventually(|| (slow.host.most_at_once() > 0).then_some(())).expect("its host holds it");
    });
}

/// purlis stops once a start has got as far as `reaches` waits for: its chat is told it was lost.
fn a_restart_cuts_off_a_start(reaches: impl FnOnce(&Slow)) {
    let slow = a_steward_whose_host_is_slow();
    let record = crate::dispatchlost::path_of(slow.held.root());
    assert!(!record.exists());
    slow.starting();
    reaches(&slow);

    // purlis stops here: what the next launch reads is what is on the disk now.
    let id = slow.held.chats().id_of(slow.steward).expect("its id");
    let left = std::fs::read(&record).expect("the start is recorded once its command is answered");
    let next = tempfile::tempdir().unwrap();
    let there = crate::dispatchlost::path_of(next.path());
    std::fs::create_dir_all(there.parent().unwrap()).unwrap();
    std::fs::write(&there, left).unwrap();
    let root = next.path().to_path_buf();
    let launched = crate::dispatchlost::Record::new(root, Arc::new(|_| None));
    let lost = launched.told(|one| (one == id).then_some(slow.steward));

    assert_eq!(lost.len(), 1, "{lost:?}");
    let (chat, lost) = lost.into_iter().next().unwrap();
    assert_eq!(
        (chat, lost.task.as_str()),
        (slow.steward, "check the queue")
    );
    assert_eq!(lost.said(), "it was starting");
    crate::handoff::tell_lost(&slow.held, chat, lost.task.clone(), &lost.said());
    let word = slow.last_word();
    assert_eq!(word.answered, Some(Told::Lost), "{word:?}");

    // And one that ends with purlis still running leaves nothing for a launch to tell.
    slow.host.lets_announced_go();
    let word = slow.last_word();
    assert_eq!(word.answered, Some(Told::Started), "{word:?}");
    eventually(|| (!record.exists()).then_some(())).expect("nothing starts any more");
}

#[test]
fn a_start_its_askers_stop_refuses_after_its_answer_is_no_failed_task() {
    // A task mid-turn, so its stop waits for the turn to end and holds it meanwhile.
    let slow = slow_for(|held, id, steward| {
        let task = a_task_of(held, id, steward, "look after the queue");
        works(held, task);
        task
    });
    let record = crate::dispatchlost::path_of(slow.held.root());
    let task = slow.starting();
    assert!(record.exists());

    crate::stopping::press_in_a_test(&slow.held, slow.steward, false).expect("stopped");
    slow.host.lets_announced_go();
    eventually(|| (!record.exists()).then_some(())).expect("the start is over");

    assert!(
        slow.held.chats().shown_name(task).is_none(),
        "it runs nothing"
    );
    assert_eq!(slow.folders(), Vec::<PathBuf>::new(), "its folder is gone");
    let records = dispatch_records(&slow.held);
    assert!(
        records.iter().all(|one| !one.did_not_start),
        "no failed row, under its number or another: {records:?}"
    );
    let told = told_on_its_next_turn(&slow.held, slow.steward);
    assert!(
        told.iter()
            .all(|one| !one.summary.contains(crate::stopping::STARTS_NOTHING)),
        "no failed report: {told:?}"
    );
}

#[test]
fn a_wait_on_a_task_still_starting_waits_and_says_so() {
    let slow = a_steward_whose_host_is_slow();
    let task = slow.starting();

    let Answered::Waited { of, name, what } = slow.asks(What::Wait {
        of: task,
        within_secs: 1,
    }) else {
        panic!("a wait's end");
    };

    assert_eq!((of, name.as_str()), (task, "check the queue"));
    assert!(
        matches!(&what, Waited::Running { state } if state.starts_with("being started")),
        "{what:?}"
    );
    slow.host.lets_announced_go();
    slow.last_word();
}
