// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A stop this window leaves to the project's home** (#2226): the home carries it out, and the
//! window draws it, closes the chat once it is over, and does itself what the home leaves to it.
//!
//! On the pretend session host, with a home that says what the test has it say.

use std::sync::Mutex;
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

    /// Its stops are over, and its window asks.
    fn has_ended_them(&self, held: &Held) {
        self.under_way.lock().unwrap().clear();
        held.hooks().home().changed();
    }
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
    held.hooks().home().tell_through(Arc::new({
        let home = Arc::clone(&home);
        move |telling, _| home.answers(&telling)
    }));
    until("the window hears from the home", || {
        held.hooks().home().stops_chats()
    });
    home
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

#[test]
fn a_home_that_carries_out_no_stop_is_told_of_none() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    rests(&held, task);
    host.names_its_programs();
    held.hooks().home().tell_through(Arc::new(|telling, _| {
        assert_eq!(telling.presses, vec![]);
        Ok(HomeHolds::default())
    }));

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
    held.hooks().home().changed();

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
        held.hooks().home().changed();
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
