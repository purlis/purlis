// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A stop is carried out in the home**, with a window there or none (#2226).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use purlis_host::Decider as _;
use purlis_session_protocol::session::Whose as Typist;

use super::settles::{ASKER, TASK, a_task, its_record, on, reporting};
use super::*;
use crate::dispatchlimits::Reached;
use crate::handback::{self, For, Handback, Outcome};
use crate::hookwire::{Conversation, Report};
use crate::state::{Detail, Event};
use crate::stops::Way;
use crate::stops::presses::{Press, Pressed, Taken, Whose};

/// The programs a host runs, and what was done to each.
#[derive(Default)]
struct Programs {
    runs: Mutex<Vec<(u32, String)>>,
    typed: Mutex<Vec<(String, String)>>,
    ended: Mutex<Vec<String>>,
    /// The programs kept for the next host, and what was typed by then.
    kept: Mutex<Vec<(String, usize)>>,
    moved: Mutex<usize>,
}

impl purlis_host::Hands for Programs {
    fn program_of(&self, number: u32) -> Option<String> {
        let runs = lock(&self.runs);
        let one = runs.iter().find(|(chat, _)| *chat == number)?;
        Some(one.1.clone())
    }

    fn types(&self, program: &str, bytes: &[u8]) -> Result<(), String> {
        let line = String::from_utf8_lossy(bytes).into_owned();
        lock(&self.typed).push((program.to_owned(), line));
        Ok(())
    }

    fn ends(&self, program: &str) -> Result<(), String> {
        lock(&self.ended).push(program.to_owned());
        Ok(())
    }

    fn keeps(&self, program: &str) {
        let typed = lock(&self.typed).len();
        lock(&self.kept).push((program.to_owned(), typed));
    }

    fn home_moved(&self) {
        *lock(&self.moved) += 1;
    }
}

/// A home whose window told it of `chats`, each running, and what its host and channel keep.
struct Stage {
    home: Arc<Home>,
    programs: Arc<Programs>,
    board: Arc<Mutex<Board>>,
}

impl Stage {
    fn new(root: &Path, chats: Vec<ChatFacts>) -> Self {
        let home = Home::known_to_itself(Home::of(root));
        let programs = Arc::new(Programs::default());
        let board = Arc::new(Mutex::new(Board::new()));
        let reads = Arc::clone(&board);
        home.given_hands(Arc::clone(&programs) as Arc<dyn purlis_host::Hands>);
        home.given_board(Arc::new(move || {
            serde_json::to_value(lock(&reads).kept()).expect("a board")
        }));
        for one in &chats {
            lock(&programs.runs).push((one.chat, run_of(one.chat)));
            opened(&board, one.chat);
            home.starts(one.chat);
        }
        home.held_by(WINDOW);
        let told = Telling {
            whole: true,
            chats,
            ..Telling::default()
        };
        tell(&*home, told);
        Self {
            home,
            programs,
            board,
        }
    }

    /// Chat `chat`'s harness says `event`, as its host hears it.
    fn says(&self, chat: u32, event: Event) {
        lock(&self.board).reported(&Report {
            chat,
            event,
            conversation: Conversation::Named("its-own".to_owned()),
            pid: Some(4007),
            agent: None,
            detail: Detail::default(),
        });
        purlis_host::Decider::moved(&*self.home, chat);
    }

    /// Chat `chat` has had a turn, and waits for the person's next line.
    fn waits(&self, chat: u32) {
        self.says(chat, Event::UserPromptSubmit);
        self.says(chat, Event::Stop);
    }

    fn presses(&self, press: &Press) -> Vec<(u32, Taken)> {
        self.home.pressed(WINDOW, press).expect("its window's")
    }

    fn typed(&self) -> Vec<(String, String)> {
        lock(&self.programs.typed).clone()
    }

    fn ended(&self) -> Vec<String> {
        lock(&self.programs.ended).clone()
    }

    /// The task reports, as a harness's command does, on connection 1.
    fn reports(&self) -> Option<Answer> {
        let ticket = match on(&*self.home, 1, &Ask::Ticket { chat: TASK })? {
            Answer::Ticket { ticket } => ticket,
            other => panic!("{other:?}"),
        };
        on(&*self.home, 1, &reporting(&ticket, Outcome::Done))
    }
}

fn opened(board: &Mutex<Board>, chat: u32) {
    let conversation = Some("its-own".to_owned());
    lock(board).opened(
        chat,
        Some(crate::harness::Harness::ClaudeCode),
        conversation,
    );
}

fn run_of(chat: u32) -> String {
    format!("run-{chat}")
}

fn press_of(id: &str, way: Way, chats: &[u32]) -> Press {
    Press {
        id: id.to_owned(),
        chats: chats
            .iter()
            .map(|chat| Pressed {
                chat: *chat,
                id: a_chat(*chat).id,
                program: run_of(*chat),
            })
            .collect(),
        way,
        whose: Whose::Person,
        home: None,
    }
}

/// Waits until `so`, which other threads bring about.
fn until(what: &str, so: impl Fn() -> bool) {
    let by = Instant::now() + Duration::from_secs(20);
    while !so() {
        assert!(Instant::now() < by, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn left_for_the_asker(root: &Path) -> Handback {
    let mut waiting = handback::take(root, For::Chat(ASKER));
    assert_eq!(waiting.len(), 1);
    waiting.remove(0)
}

#[test]
fn a_stop_asks_for_a_last_report_and_ends_the_task_once_it_is_in() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);

    let press = press_of("one", Way::Report, &[TASK]);
    assert_eq!(stage.presses(&press), vec![(TASK, Taken::Here)]);
    until("its line", || !stage.typed().is_empty());
    assert_eq!(
        stage.typed(),
        vec![(run_of(TASK), crate::stops::sent_as(true))]
    );
    // The same press, asked again, types nothing more.
    assert_eq!(stage.presses(&press), vec![(TASK, Taken::Here)]);

    // Its window is there, and the report is still the home's to take.
    stage.says(TASK, Event::UserPromptSubmit);
    let answer = stage.reports();
    assert!(
        matches!(answer, Some(Answer::Reported { .. })),
        "{answer:?}"
    );
    stage.says(TASK, Event::Stop);

    until("its end", || !stage.ended().is_empty());
    assert_eq!(stage.ended(), vec![run_of(TASK)]);
    assert_eq!(stage.typed().len(), 1);
    let record = dispatchrecord::read(root, &id).expect("its record");
    assert!(!record.running());
    assert_eq!(record.ended_by, Some(dispatchrecord::EndedBy::Person));
    until("the stop's end", || !stage.home.stops.holds(TASK));
    let left = left_for_the_asker(root);
    assert_eq!(left.summary, "The rollout is healthy.");
    assert!(left.stopped.is_some(), "it says that it was stopped");
}

#[test]
fn a_stop_goes_on_once_its_window_has_gone() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);
    stage.presses(&press_of("one", Way::Report, &[TASK]));
    stage.home.let_go_by(WINDOW);
    until("its line", || !stage.typed().is_empty());

    stage.says(TASK, Event::UserPromptSubmit);
    // It ends its turn with no report: that is said in its place.
    stage.says(TASK, Event::Stop);

    until("its end", || !stage.ended().is_empty());
    let left = left_for_the_asker(root);
    assert_eq!(left.summary, "");
    assert!(left.stopped.is_some());
}

#[test]
fn now_ends_the_task_at_once_and_says_so_to_the_chat_that_asked() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.says(TASK, Event::UserPromptSubmit);

    stage.presses(&press_of("one", Way::Now, &[TASK]));

    until("its end", || !stage.ended().is_empty());
    assert_eq!(stage.typed(), vec![]);
    let record = dispatchrecord::read(root, &id).expect("its record");
    assert_eq!(record.ended_by, Some(dispatchrecord::EndedBy::Person));
    assert!(left_for_the_asker(root).stopped.is_some());
}

#[test]
fn a_second_press_ends_now_the_task_that_was_asked_for_its_report() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);
    stage.presses(&press_of("one", Way::Report, &[TASK]));
    until("its line", || !stage.typed().is_empty());

    let now = press_of("two", Way::Now, &[TASK]);
    assert_eq!(stage.presses(&now), vec![(TASK, Taken::Here)]);

    until("its end", || !stage.ended().is_empty());
    until("the stop's end", || !stage.home.stops.holds(TASK));
    // A press that comes late finds the run ended, and ends no run after it.
    lock(&stage.programs.runs).clear();
    lock(&stage.programs.runs).push((TASK, "run-after".to_owned()));
    let late = press_of("three", Way::Now, &[TASK]);
    assert_eq!(stage.presses(&late), vec![(TASK, Taken::Gone)]);
    assert_eq!(stage.ended(), vec![run_of(TASK)]);
}

#[test]
fn a_press_is_believed_only_from_a_window_that_holds_the_project() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    let press = press_of("one", Way::Now, &[TASK]);

    assert!(stage.home.pressed(WINDOW + 1, &press).is_err());
    stage.home.let_go_by(WINDOW);
    assert!(stage.home.pressed(WINDOW, &press).is_err());

    assert!(!stage.home.stops.holds(TASK));
    assert_eq!(stage.ended(), Vec::<String>::new());
}

#[test]
fn what_the_home_cannot_finish_is_left_to_the_window() {
    let plane = plane(OPEN);
    let root = plane.path();
    let no_harness = ChatFacts {
        harness: None,
        ..a_task(Owed::Due)
    };
    let hibernated = ChatFacts {
        hibernated: true,
        ..a_task(Owed::Due)
    };
    let mut handed_off = a_task(Owed::Due);
    if let Some(from) = &mut handed_off.from {
        from.mode = Mode::Handoff;
    }
    for task in [no_harness, hibernated, handed_off] {
        let stage = Stage::new(root, vec![a_chat(ASKER), task]);
        let press = press_of("one", Way::Now, &[TASK]);
        assert_eq!(stage.presses(&press), vec![(TASK, Taken::NotHere)]);
        assert!(!stage.home.stops.holds(TASK));
    }
    // One whose program this home does not run, as a runner's.
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    lock(&stage.programs.runs).clear();
    let press = press_of("one", Way::Now, &[TASK]);
    assert_eq!(stage.presses(&press), vec![(TASK, Taken::NotHere)]);
}

#[test]
fn nothing_is_typed_into_a_task_the_person_has_typed_in() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);
    stage.home.typed(TASK, Some(Typist::Person));

    stage.presses(&press_of("one", Way::Report, &[TASK]));

    until("its end", || !stage.ended().is_empty());
    assert_eq!(stage.typed(), vec![]);
}

#[test]
fn a_task_stopped_at_a_limit_is_told_which_and_so_is_the_chat_that_asked() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);
    let reached = Reached::Tokens {
        limit: 5_000,
        used: 6_000,
    };
    let press = Press {
        whose: Whose::Limit { reached },
        ..press_of("one", Way::Report, &[TASK])
    };

    stage.presses(&press);
    until("its line", || !stage.typed().is_empty());
    assert_eq!(
        stage.typed(),
        vec![(run_of(TASK), crate::stops::sent_at_a_limit(reached))]
    );
    // The person ends it now: it was the limit that stopped it all the same.
    stage.presses(&press_of("two", Way::Now, &[TASK]));

    until("its end", || !stage.ended().is_empty());
    let record = dispatchrecord::read(root, &id).expect("its record");
    assert_eq!(record.ended_by, Some(dispatchrecord::EndedBy::Limit));
    assert!(left_for_the_asker(root).stopped.is_some());
}

/// The host tells a home of its windows under a hold of its own, so a home that called its host
/// with what that waits for held would stop both.
#[test]
fn the_home_holds_nothing_its_windows_wait_for_while_it_asks_its_host() {
    struct Waits {
        home: std::sync::OnceLock<std::sync::Weak<Home>>,
        ended: Mutex<bool>,
    }
    impl Waits {
        /// As the host's own hold has it: a link comes, on another thread, before this returns.
        fn a_link_comes(&self) {
            let home = self.home.get().and_then(std::sync::Weak::upgrade);
            let home = home.expect("a home");
            let (done, came) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                home.held_by(WINDOW + 1);
                let _ = done.send(());
            });
            came.recv_timeout(Duration::from_secs(20))
                .expect("the link is taken");
        }
    }
    impl purlis_host::Hands for Waits {
        fn program_of(&self, number: u32) -> Option<String> {
            self.a_link_comes();
            Some(run_of(number))
        }
        fn types(&self, _program: &str, _bytes: &[u8]) -> Result<(), String> {
            self.a_link_comes();
            Ok(())
        }
        fn ends(&self, _program: &str) -> Result<(), String> {
            self.a_link_comes();
            *lock(&self.ended) = true;
            Ok(())
        }
    }
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let home = Home::known_to_itself(Home::of(root));
    let waits = Arc::new(Waits {
        home: std::sync::OnceLock::new(),
        ended: Mutex::new(false),
    });
    let _ = waits.home.set(Arc::downgrade(&home));
    home.given_hands(Arc::clone(&waits) as Arc<dyn purlis_host::Hands>);
    home.held_by(WINDOW);
    let told = Telling {
        whole: true,
        chats: vec![a_chat(ASKER), a_task(Owed::Due)],
        ..Telling::default()
    };
    tell(&*home, told);

    let press = press_of("one", Way::Now, &[TASK]);
    home.pressed(WINDOW, &press).expect("taken");

    until("its end", || *lock(&waits.ended));
}

/// What the window on [`WINDOW`] is answered, having told `presses`.
fn stops_said(home: &Home, presses: Vec<Press>) -> StopsHere {
    let told = Telling {
        presses,
        ..Telling::default()
    };
    tell(home, told).stops.expect("a home that stops chats")
}

#[test]
fn a_window_is_told_what_became_of_its_press_until_the_chat_has_ended() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);

    let said = stops_said(&stage.home, vec![press_of("one", Way::Report, &[TASK])]);
    assert_eq!(
        said.answers,
        vec![("one".to_owned(), vec![(TASK, Taken::Here)])]
    );
    let under_way = StopUnderWay {
        chat: TASK,
        program: run_of(TASK),
        limit: None,
    };
    assert_eq!(said.under_way, vec![under_way]);
    until("its line", || !stage.typed().is_empty());
    until("its windows are told", || *lock(&stage.programs.moved) > 0);

    stage.says(TASK, Event::UserPromptSubmit);
    stage.says(TASK, Event::Stop);
    until("the stop's end", || !stage.home.stops.holds(TASK));

    // Told until the window says it knows, however often it asks.
    let ask = || tell(&*stage.home, Telling::default());
    let settled = ask().settled;
    assert_eq!(settled.len(), 1);
    assert_eq!((settled[0].chat, settled[0].owes), (TASK, Owed::Failed));
    assert_eq!(ask().settled, settled);
    assert_eq!(ask().stops.expect("stops").under_way, vec![]);
    let knows = Telling {
        knows: vec![settled[0].settlement.clone()],
        ..Telling::default()
    };
    assert_eq!(tell(&*stage.home, knows).settled, vec![]);
    assert_eq!(ask().settled, vec![]);
}

#[test]
fn a_stop_is_kept_for_the_next_host_before_its_line_is_typed() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);
    stage.presses(&press_of("one", Way::Report, &[TASK]));
    until("its line", || !stage.typed().is_empty());

    let kept = lock(&stage.programs.kept).clone();
    assert!(!kept.is_empty());
    assert!(kept.iter().all(|(_, typed)| *typed == 0), "{kept:?}");
    let said = stage.home.stop_to_keep(TASK).expect("kept");
    assert!(said["deadline"].is_i64(), "{said}");
    // Ids and times alone.
    let text = said.to_string() + &format!("{:?}", stage.home.stop_kept(TASK));
    assert!(
        !text.contains("chat 3") && !text.contains("check prod"),
        "{text}"
    );
}

/// The next host's home, which `kept` of the task's stop was handed to.
fn after_a_restart(root: &Path, kept: &serde_json::Value) -> Stage {
    let stage = Stage::new(root, vec![]);
    stage.home.let_go_by(WINDOW);
    lock(&stage.programs.runs).push((TASK, run_of(TASK)));
    opened(&stage.board, TASK);
    stage.home.takes_a_stop_over(TASK, kept);
    stage
}

fn kept_of_a_stop(root: &Path) -> serde_json::Value {
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);
    stage.presses(&press_of("one", Way::Report, &[TASK]));
    until("its line", || !stage.typed().is_empty());
    stage.home.stop_to_keep(TASK).expect("kept")
}

#[test]
fn a_home_started_again_types_nothing_twice_and_ends_the_chat_as_its_turn_ends() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let kept = kept_of_a_stop(root);
    let stage = after_a_restart(root, &kept);

    stage.says(TASK, Event::UserPromptSubmit);
    // The window that is back asks by the press it made, of the home it told.
    stage.home.held_by(WINDOW);
    let told = Telling {
        whole: true,
        chats: vec![a_chat(ASKER), a_task(Owed::Due)],
        ..Telling::default()
    };
    tell(&*stage.home, told);
    let again = Press {
        home: Some("the last home".to_owned()),
        ..press_of("one", Way::Report, &[TASK])
    };
    assert_eq!(stage.presses(&again), vec![(TASK, Taken::Here)]);
    assert_eq!(stage.ended(), Vec::<String>::new());
    stage.says(TASK, Event::Stop);

    until("its end", || !stage.ended().is_empty());
    assert_eq!(stage.typed(), vec![]);
    assert!(
        !dispatchrecord::read(root, &id)
            .expect("its record")
            .running()
    );
    assert!(left_for_the_asker(root).stopped.is_some());
}

#[test]
fn a_home_started_again_ends_the_chat_at_the_deadline_it_had() {
    let plane = plane(OPEN);
    let root = plane.path();
    let id = its_record(root);
    let mut kept = kept_of_a_stop(root);
    kept["deadline"] = json!(jiff::Timestamp::now().as_millisecond() - 1);

    let stage = after_a_restart(root, &kept);

    until("its end", || !stage.ended().is_empty());
    assert_eq!(stage.typed(), vec![]);
    // No window told this home whose task it is, so it says nothing: its record is settled by
    // what sees its program end.
    assert!(
        dispatchrecord::read(root, &id)
            .expect("its record")
            .running()
    );
    assert_eq!(handback::take(root, For::Chat(ASKER)).len(), 0);
}

#[test]
fn a_stop_nothing_was_kept_of_is_not_begun_again() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);
    let again = Press {
        home: Some("the last home".to_owned()),
        ..press_of("one", Way::Report, &[TASK])
    };
    assert_eq!(stage.presses(&again), vec![(TASK, Taken::NotKnown)]);
    // Nobody stops it: a window that asks is told of no stop under way, and it runs on.
    assert_eq!(stops_said(&stage.home, vec![]).under_way, vec![]);
    assert_eq!((stage.typed(), stage.ended()), (vec![], vec![]));
}

#[test]
fn a_stop_that_ends_as_its_window_asks_is_said_to_be_under_way_once_more() {
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    // What was under way before the home read what it had settled, and is over since.
    let before = StopUnderWay {
        chat: TASK,
        program: run_of(TASK),
        limit: None,
    };

    let said = stage.home.stops_here(WINDOW, &[], vec![before.clone()]);

    let said = said.expect("its window's").expect("it stops chats");
    assert_eq!(said.under_way, vec![before]);
    // It hears that it is over the next time, with what was settled told before.
    assert_eq!(stops_said(&stage.home, vec![]).under_way, vec![]);
}

#[test]
fn a_window_from_before_has_nothing_stopped_and_drops_what_the_home_says_of_stops() {
    /// What a window before 1.135 reads of the home's answer.
    #[derive(serde::Deserialize)]
    struct HomeHoldsBefore {
        unattended: Vec<(u32, Option<String>)>,
    }
    let plane = plane(OPEN);
    let root = plane.path();
    its_record(root);
    let stage = Stage::new(root, vec![a_chat(ASKER), a_task(Owed::Due)]);
    stage.waits(TASK);

    let told = json!({"chats": [a_task(Owed::Due)]});
    let holds = purlis_host::Decider::told(&*stage.home, WINDOW, told).expect("kept");

    assert_eq!(holds["stops"].get("under_way"), None);
    let read: HomeHoldsBefore = serde_json::from_value(holds).expect("it is read as before");
    assert_eq!(read.unattended, vec![]);
    assert!(!stage.home.stops.holds(TASK));
    assert_eq!((stage.typed(), stage.ended()), (vec![], vec![]));
}

#[test]
fn a_home_from_before_drops_a_press_and_says_nothing_of_stops() {
    /// What a home before 1.135 reads of a telling.
    #[derive(serde::Deserialize)]
    struct TellingBefore {
        #[serde(default)]
        chats: Vec<ChatFacts>,
    }
    let telling = Telling {
        chats: vec![a_task(Owed::Due)],
        presses: vec![press_of("one", Way::Now, &[TASK])],
        ..Telling::default()
    };
    let told = serde_json::to_value(telling).expect("told");
    let read: TellingBefore = serde_json::from_value(told).expect("it is read as before");
    assert_eq!(read.chats, vec![a_task(Owed::Due)]);

    // Its answer has no word of stops, which leaves each to the window.
    let holds: HomeHolds = serde_json::from_value(json!({"unattended": []})).expect("read");
    assert_eq!(holds.stops, None);
    // As has a home that was given nothing to carry a stop out with.
    let plane = plane(OPEN);
    let home = a_home(plane.path(), vec![a_chat(ASKER), a_task(Owed::Due)]);
    let press = press_of("one", Way::Now, &[TASK]);
    let told = Telling {
        presses: vec![press],
        ..Telling::default()
    };
    assert_eq!(tell(&*home, told).stops, None);
}
