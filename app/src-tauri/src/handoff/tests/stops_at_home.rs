// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A stop this window leaves to the project's home** (#2226): the home carries it out, and the
//! window draws it, closes the chat once it is over, and does itself what the home leaves to it.
//!
//! On the pretend session host, with a home that says what the test has it say.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use purlis_core::decider::{HomeHolds, StopUnderWay, StopsHere, Telling};
use purlis_core::stops::presses::{Press, Taken, Whose};

use super::*;
use crate::stopping::Way;

/// A home that answers each press with `takes`, or not at all.
#[derive(Default)]
struct AtHome {
    takes: Mutex<Option<Taken>>,
    pressed: Mutex<Vec<Press>>,
    under_way: Mutex<Vec<StopUnderWay>>,
}

impl AtHome {
    fn answers(&self, telling: &Telling) -> Result<HomeHolds, String> {
        let mut pressed = self.pressed.lock().unwrap();
        pressed.extend(telling.presses.iter().cloned());
        let takes = *self.takes.lock().unwrap();
        let mut answers = Vec::new();
        for press in &telling.presses {
            let Some(takes) = takes else {
                return Err("it does not answer".to_owned());
            };
            let of = press.chats.iter().map(|one| (one.chat, takes)).collect();
            answers.push((press.id.clone(), of));
            if takes == Taken::Here {
                let begun = press.chats.iter().map(|one| StopUnderWay {
                    chat: one.chat,
                    program: one.program.clone(),
                    limit: None,
                });
                self.under_way.lock().unwrap().extend(begun);
            }
        }
        Ok(HomeHolds {
            stops: Some(StopsHere {
                home: "a-home".to_owned(),
                answers,
                under_way: self.under_way.lock().unwrap().clone(),
            }),
            ..HomeHolds::default()
        })
    }

    fn presses(&self) -> Vec<Press> {
        self.pressed.lock().unwrap().clone()
    }

    /// Its stops are over, and its window is told that they moved.
    fn has_ended_them(&self, held: &Held) {
        self.under_way.lock().unwrap().clear();
        held.hooks().home().moved();
    }
}

/// What asks a home that gives no list of what it masks.
fn has_no_list() -> crate::homefacts::AsksFor {
    Arc::new(|_, _| Err("it has no such list".to_owned()))
}

fn until(what: &str, so: impl Fn() -> bool) {
    let by = Instant::now() + Duration::from_secs(20);
    while !so() {
        assert!(Instant::now() < by, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `held`'s home is one that answers each press with `takes`, and its window has heard from it.
fn a_home_that(held: &Held, host: &Pretend, takes: Option<Taken>) -> Arc<AtHome> {
    host.names_its_programs();
    let home = Arc::new(AtHome::default());
    *home.takes.lock().unwrap() = takes;
    held.hooks().home().tell_through(
        Arc::new({
            let home = Arc::clone(&home);
            move |telling, _| home.answers(&telling)
        }),
        has_no_list(),
    );
    until("the window hears from the home", || {
        held.hooks().home().stops_chats()
    });
    home
}

/// `held`'s home is there and answers nothing until it is let to, as `answers` then does.
fn a_home_not_heard_from(
    held: &Held,
    host: &Pretend,
    answers: impl Fn(&Telling) -> Result<HomeHolds, String> + Send + Sync + 'static,
) -> Arc<AtomicBool> {
    host.names_its_programs();
    let may = Arc::new(AtomicBool::new(false));
    held.hooks().home().tell_through(
        Arc::new({
            let may = Arc::clone(&may);
            move |telling, _| {
                let by = Instant::now() + Duration::from_secs(20);
                while !may.load(Ordering::SeqCst) && Instant::now() < by {
                    std::thread::sleep(Duration::from_millis(5));
                }
                answers(&telling)
            }
        }),
        has_no_list(),
    );
    assert!(held.hooks().home().is_not_heard_from());
    may
}

fn ends(held: &Held, task: u32, way: Way) {
    let held = kept(held);
    bounded("the person's end of a task", move || {
        crate::stopping::end_task_in_a_test(&held, task, way, false)
    })
    .expect("a stop");
}

fn is_open(held: &Held, chat: u32) -> bool {
    open_chats(held).contains(&chat)
}

#[test]
fn a_stop_the_home_takes_is_carried_out_there_and_drawn_here_until_it_is_over() {
    let (_plane, host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, Some(Taken::Here));

    ends(&held, task, Way::Report);

    until("the home is told", || home.presses().len() == 1);
    let press = home.presses().remove(0);
    assert_eq!((press.way, press.whose), (Way::Report, Whose::Person));
    assert_eq!(press.chats[0].chat, task);
    assert_eq!(press.chats[0].program, format!("run-{task}"));
    // The home asks for its report: this window types nothing, and says that it is stopping.
    assert!(host.typed(task).is_empty());
    assert!(held.stopping().is_stopping(task));
    assert!(is_open(&held, task));

    home.has_ended_them(&held);

    until("the task is closed here", || !is_open(&held, task));
    assert!(!held.stopping().is_stopping(task));
    // Its home had said nothing to the chat that asked, so this window did, once.
    let told = purlis_core::handback::take(held.root(), For::Chat(steward));
    assert_eq!(told.len(), 1);
    assert!(told[0].stopped.is_some());
    assert!(is_open(&held, steward));
}

#[test]
fn a_stop_the_home_leaves_is_this_window_s_and_is_told_the_home_once() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, Some(Taken::NotHere));

    ends(&held, task, Way::Report);

    // As every stop was carried out: its line, typed here.
    let line = crate::stopping::sent_as(true).into_bytes();
    until("the task is asked for its report", || {
        host.typed(task).contains(&line)
    });
    assert!(held.stopping().is_stopping(task));
    assert_eq!(home.presses().len(), 1);
}

/// #10619: the home whose link ended is told nothing more, and it may be stopping the chat still.
#[test]
fn a_stop_pressed_while_the_link_to_the_home_is_down_is_told_to_the_next_one() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let before = a_home_that(&held, &host, Some(Taken::Here));
    let home = held.hooks().home();
    home.is_gone(home.number());

    ends(&held, task, Way::Report);

    assert!(held.stopping().is_stopping(task), "it is drawn at once");
    let next = a_home_that(&held, &host, Some(Taken::Here));
    until("the next home is told", || next.presses().len() == 1);
    assert_eq!(before.presses(), vec![]);
    assert!(host.typed(task).is_empty());
    assert!(is_open(&held, task));
}

/// #10619: there is no home to wait for.
#[test]
fn a_stop_pressed_where_the_host_is_no_home_is_this_window_s_at_once() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let before = a_home_that(&held, &host, Some(Taken::Here));
    let home = held.hooks().home();
    home.is_gone(home.number());
    home.is_none();

    ends(&held, task, Way::Report);

    assert!(!crate::stopping::is_at_home_in_a_test(&held, task));
    let line = crate::stopping::sent_as(true).into_bytes();
    assert_eq!(host.typed(task), vec![line]);
    assert_eq!(before.presses(), vec![]);
}

/// #10619: the home it was left to may be stopping the chat still.
#[test]
fn a_stop_left_to_a_home_stays_that_one_s_where_the_next_host_is_none() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let before = a_home_that(&held, &host, Some(Taken::Here));
    ends(&held, task, Way::Report);
    until("the home is told", || before.presses().len() == 1);
    let home = held.hooks().home();
    home.is_gone(home.number());

    home.is_none();

    assert!(crate::stopping::is_at_home_in_a_test(&held, task));
    assert!(held.stopping().is_stopping(task));
    assert!(host.typed(task).is_empty());
    // Asked to again, it is not hurried. Ended now, its run ends, though no home answers for it.
    ends(&held, task, Way::Report);
    assert!(crate::stopping::is_at_home_in_a_test(&held, task));
    assert!(host.typed(task).is_empty());
    assert!(host.programs_ended().is_empty());
    ends(&held, task, Way::Now);
    until("the run is ended by its id", || {
        host.programs_ended() == [format!("run-{task}")]
    });
}

/// #10619: the person was told that the home did not answer, and that the next stop ends it now.
#[test]
fn a_stop_a_home_left_unanswered_is_ended_by_the_next_one_where_the_next_host_is_none() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let before = a_home_that(&held, &host, None);
    ends(&held, task, Way::Report);
    until("the home is told", || !before.presses().is_empty());
    let home = held.hooks().home();
    home.is_gone(home.number());
    home.is_none();
    crate::stopping::said_unanswered_in_a_test(&held);
    assert!(host.programs_ended().is_empty());

    ends(&held, task, Way::Report);

    until("the run is ended by its id", || {
        host.programs_ended() == [format!("run-{task}")]
    });
    assert!(host.typed(task).is_empty());
}

#[test]
fn a_stop_whose_home_took_it_and_went_is_said_so_and_ended_by_the_next_one() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let before = a_home_that(&held, &host, Some(Taken::Here));
    ends(&held, task, Way::Report);
    until("the home is told", || !before.presses().is_empty());
    until("the home has it", || {
        !held.hooks().home().stopping_there().is_empty()
    });
    let home = held.hooks().home();
    home.is_gone(home.number());
    let ending = crate::stopping::task_ending_of(&held, task).expect("a task");
    assert_eq!(ending.unanswered, None);

    crate::stopping::said_unanswered_in_a_test(&held);

    let ending = crate::stopping::task_ending_of(&held, task).expect("a task");
    assert_eq!(ending.unanswered, Some(true));
    assert!(host.programs_ended().is_empty());
    ends(&held, task, Way::Report);
    until("the run is ended by its id", || {
        host.programs_ended() == [format!("run-{task}")]
    });
    assert!(host.typed(task).is_empty());
}

#[test]
fn a_stop_whose_home_went_goes_on_at_one_that_comes_in_time() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let before = a_home_that(&held, &host, Some(Taken::Here));
    ends(&held, task, Way::Report);
    until("the home has it", || {
        !held.hooks().home().stopping_there().is_empty()
    });
    let home = held.hooks().home();
    home.is_gone(home.number());

    let next = Arc::new(AtHome::default());
    *next.under_way.lock().unwrap() = before.under_way.lock().unwrap().clone();
    held.hooks().home().tell_through(
        Arc::new({
            let next = Arc::clone(&next);
            move |telling, _| next.answers(&telling)
        }),
        has_no_list(),
    );
    until("the window hears from the next one", || {
        held.hooks().home().stops_chats()
    });
    crate::stopping::said_unanswered_in_a_test(&held);

    let ending = crate::stopping::task_ending_of(&held, task).expect("a task");
    assert_eq!((ending.stopping, ending.unanswered), (true, None));
    assert!(host.programs_ended().is_empty());
    next.has_ended_them(&held);
    until("the task is closed here", || !is_open(&held, task));
}

#[test]
fn a_home_that_carries_out_no_stop_is_told_of_none() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    host.names_its_programs();
    held.hooks().home().tell_through(
        Arc::new(|telling, _| {
            assert_eq!(telling.presses, vec![]);
            Ok(HomeHolds::default())
        }),
        has_no_list(),
    );
    until("the window hears from the home", || {
        !held.hooks().home().is_not_heard_from()
    });

    ends(&held, task, Way::Report);

    let line = crate::stopping::sent_as(true).into_bytes();
    assert_eq!(host.typed(task), vec![line]);
}

#[test]
fn a_home_that_never_answers_is_said_so_and_an_end_now_does_not_wait_for_it() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, None);

    ends(&held, task, Way::Report);
    until("the home is told", || !home.presses().is_empty());
    // It may have it, so this window neither types nor ends anything.
    assert!(host.typed(task).is_empty());
    assert!(host.programs_ended().is_empty());
    assert!(held.stopping().is_stopping(task));

    ends(&held, task, Way::Now);

    until("the run is ended by its id", || {
        host.programs_ended() == [format!("run-{task}")]
    });
    // Its program ended, and the home has not said a word: this window ends the stop.
    crate::stopping::exited(&kept(&held), task);
    until("the task is closed here", || !is_open(&held, task));
}

#[test]
fn a_window_that_comes_back_draws_the_stop_its_home_goes_on_with() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, Some(Taken::Here));
    assert!(!held.stopping().is_stopping(task));

    home.under_way.lock().unwrap().push(StopUnderWay {
        chat: task,
        program: format!("run-{task}"),
        limit: None,
    });
    held.hooks().home().moved();

    until("it is drawn as stopping", || {
        held.stopping().is_stopping(task)
    });
    assert_eq!(home.presses(), vec![], "nothing is pressed again");
    home.has_ended_them(&held);
    until("the task is closed here", || !is_open(&held, task));
}

#[test]
fn a_chat_the_home_is_stopping_starts_no_chat() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let _home = a_home_that(&held, &host, Some(Taken::Here));
    assert!(!crate::stopping::refuses_a_start(&held, task));

    ends(&held, task, Way::Report);

    assert!(crate::stopping::refuses_a_start(&held, task));
}

#[test]
fn a_chat_below_one_the_home_is_stopping_starts_none_though_that_one_is_not_open_here() {
    let (_plane, host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, Some(Taken::Here));
    let stops = |program: &str| {
        *home.under_way.lock().unwrap() = vec![StopUnderWay {
            chat: steward,
            program: program.to_owned(),
            limit: None,
        }];
        held.hooks().home().moved();
        until("the window hears of it", || {
            let there = held.hooks().home().stopping_there();
            there.iter().any(|one| one.program == program)
        });
    };

    // Another run of it than the one that is open here.
    stops("a-run-that-is-over");
    assert!(!crate::stopping::refuses_a_start(&held, task));

    // The chat above it is open here no more, and the home is stopping it still.
    held.close_chat(steward).expect("the chat above is closed");
    assert!(crate::stopping::refuses_a_start(&held, task));

    home.has_ended_them(&held);
    until("it is over", || {
        !crate::stopping::refuses_a_start(&held, task)
    });
}

#[test]
fn a_stop_pressed_before_the_home_is_first_heard_is_the_home_s_and_drawn_at_once() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = Arc::new(AtHome::default());
    *home.takes.lock().unwrap() = Some(Taken::Here);
    // The home is stopping it already, by a press of the window before this one.
    home.under_way.lock().unwrap().push(StopUnderWay {
        chat: task,
        program: format!("run-{task}"),
        limit: None,
    });
    let may = a_home_not_heard_from(&held, &host, {
        let home = Arc::clone(&home);
        move |telling| home.answers(telling)
    });

    ends(&held, task, Way::Report);

    assert_eq!(held.stopping().now(), vec![task], "it is drawn at once");
    may.store(true, Ordering::SeqCst);
    until("the home is told", || home.presses().len() == 1);
    // The home has typed its line. This window types none, and ends nothing.
    assert!(host.typed(task).is_empty());
    assert!(host.programs_ended().is_empty());
    assert!(is_open(&held, task));
    home.has_ended_them(&held);
    until("the task is closed here", || !is_open(&held, task));
    assert!(host.typed(task).is_empty());
}

#[test]
fn a_stop_pressed_before_an_older_home_is_first_heard_comes_back_to_this_window() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let may = a_home_not_heard_from(&held, &host, |_| Ok(HomeHolds::default()));

    ends(&held, task, Way::Report);

    assert!(host.typed(task).is_empty());
    may.store(true, Ordering::SeqCst);
    let line = crate::stopping::sent_as(true).into_bytes();
    until("the task is asked for its report", || {
        host.typed(task) == vec![line.clone()]
    });
    assert!(held.stopping().is_stopping(task));
}

#[test]
fn a_stop_begun_here_gives_way_to_the_home_that_says_it_is_stopping_the_chat() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    host.names_its_programs();
    let home = Arc::new(AtHome::default());
    let says_so = Arc::new(AtomicBool::new(false));
    held.hooks().home().tell_through(
        Arc::new({
            let (home, says_so) = (Arc::clone(&home), Arc::clone(&says_so));
            move |telling, _| {
                let holds = home.answers(&telling)?;
                let stops = holds.stops.filter(|_| says_so.load(Ordering::SeqCst));
                Ok(HomeHolds { stops, ..holds })
            }
        }),
        has_no_list(),
    );
    until("the window hears from the home", || {
        !held.hooks().home().is_not_heard_from()
    });
    ends(&held, task, Way::Report);
    let line = crate::stopping::sent_as(true).into_bytes();
    assert_eq!(host.typed(task), vec![line.clone()]);
    assert!(!crate::stopping::is_at_home_in_a_test(&held, task));

    home.under_way.lock().unwrap().push(StopUnderWay {
        chat: task,
        program: format!("run-{task}"),
        limit: None,
    });
    says_so.store(true, Ordering::SeqCst);
    held.hooks().home().moved();

    until("its stop is the home's", || {
        crate::stopping::is_at_home_in_a_test(&held, task)
    });
    // The clock of the stop that began here ends nothing.
    crate::stopping::clock_ran_out_in_a_test(&kept(&held), task, false);
    assert!(is_open(&held, task));
    assert!(host.programs_ended().is_empty());
    assert_eq!(host.typed(task), vec![line]);
    home.has_ended_them(&held);
    until("the task is closed here", || !is_open(&held, task));
}

#[test]
fn a_task_whose_stop_went_unanswered_is_ended_now_by_the_next_stop_of_it() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, None);
    ends(&held, task, Way::Report);
    until("the home is told", || !home.presses().is_empty());
    let ending = crate::stopping::task_ending_of(&held, task).expect("a task");
    assert_eq!((ending.stopping, ending.unanswered), (true, None));
    // Asked to again before the person was told anything, it is not hurried.
    ends(&held, task, Way::Report);
    assert!(host.programs_ended().is_empty());

    crate::stopping::said_unanswered_in_a_test(&held);
    let ending = crate::stopping::task_ending_of(&held, task).expect("a task");
    assert_eq!(ending.unanswered, Some(true));
    ends(&held, task, Way::Report);

    until("the run is ended by its id", || {
        host.programs_ended() == [format!("run-{task}")]
    });
    assert!(host.typed(task).is_empty());
}

#[test]
fn a_home_that_answers_as_its_stop_is_given_back_keeps_it() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, None);
    ends(&held, task, Way::Report);
    until("the home is told", || !home.presses().is_empty());

    crate::stopping::given_back_late_in_a_test(&held, vec![task], || {
        *home.takes.lock().unwrap() = Some(Taken::Here);
        home.under_way.lock().unwrap().push(StopUnderWay {
            chat: task,
            program: format!("run-{task}"),
            limit: None,
        });
        let said = StopsHere {
            home: "a-home".to_owned(),
            answers: vec![],
            under_way: home.under_way.lock().unwrap().clone(),
        };
        crate::stopping::the_home_said(&held, &[], Some(&said));
    });

    assert!(crate::stopping::is_at_home_in_a_test(&held, task));
    assert!(host.typed(task).is_empty());
    assert!(host.programs_ended().is_empty());
    home.has_ended_them(&held);
    until("the task is closed here", || !is_open(&held, task));
}

#[test]
fn an_end_now_of_a_stop_the_home_took_ends_that_run_where_the_home_does_not() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    let home = a_home_that(&held, &host, Some(Taken::Here));
    ends(&held, task, Way::Report);
    until("the home is told", || home.presses().len() == 1);

    ends(&held, task, Way::Now);

    until("the run is ended by its id", || {
        host.programs_ended() == [format!("run-{task}")]
    });
    let ways: Vec<Way> = home.presses().iter().map(|press| press.way).collect();
    assert_eq!(ways, [Way::Report, Way::Now]);
    assert!(host.typed(task).is_empty());
}
