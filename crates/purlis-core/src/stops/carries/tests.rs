// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::cell::{Cell, RefCell};
use std::sync::Mutex;

use super::super::Way;
use super::*;
use crate::state::State;

const TASK: u32 = 7;

/// A side that writes down what it does, and does nothing.
struct Side {
    stops: Mutex<Stops>,
    state: Cell<State>,
    takes_lines: bool,
    did: RefCell<Vec<String>>,
    clocks: RefCell<Vec<(u64, Clock)>>,
}

impl Side {
    fn with_a_task(state: State) -> Self {
        Self {
            stops: Mutex::default(),
            state: Cell::new(state),
            takes_lines: true,
            did: RefCell::default(),
            clocks: RefCell::default(),
        }
    }

    fn pressed(&self, way: Way) {
        let acts = self
            .stops()
            .press(&[TASK], way, |_| Some(3), |chat| self.facts(chat));
        carry_out(self, acts);
    }

    fn says(&self, what: impl Into<String>) {
        // Whatever it does, the machine is free: a report may come in meanwhile.
        assert!(self.stops.try_lock().is_ok(), "the stops are locked");
        self.did.borrow_mut().push(what.into());
    }

    fn did(&self) -> Vec<String> {
        self.did.take()
    }
}

impl Carries for Side {
    fn stops(&self) -> MutexGuard<'_, Stops> {
        self.stops.lock().unwrap()
    }
    fn facts(&self, _: u32) -> Facts {
        Facts {
            state: self.state.get(),
            asking: false,
            ask_open: false,
            turns: 1,
            shell: false,
            dispatched: true,
            task: true,
            types: true,
            measured: true,
            interrupts: true,
            cancelled: false,
        }
    }
    fn begun(&self, _: u32) {
        self.says("begun");
    }
    fn line(&self, _: u32) -> String {
        "report".to_owned()
    }
    fn is_a_task(&self, _: u32) -> bool {
        true
    }
    fn types(&self, _: u32, bytes: &[u8]) -> Result<(), String> {
        self.says(format!("typed {:?}", String::from_utf8_lossy(bytes)));
        self.takes_lines.then_some(()).ok_or("no pane".to_owned())
    }
    fn typed_its_line(&self, _: u32) {
        self.says("works again");
    }
    fn later(&self, _: u32, number: u64, _: Duration, clock: Clock) {
        self.says(format!("{clock:?}"));
        self.clocks.borrow_mut().push((number, clock));
    }
    fn ends(&self, session: u32, wrote: bool, tell: bool) {
        self.says(format!("ends, wrote {wrote}, tell {tell}"));
        self.stops().forget(session, |chat| self.facts(chat));
    }
}

#[test]
fn a_waiting_task_is_typed_its_line_and_ends_where_no_turn_is_heard() {
    let side = Side::with_a_task(State::Waiting);
    side.pressed(Way::Report);
    let typed = [
        "begun",
        "LastTurn",
        "typed \"report\"",
        "works again",
        "Unheard",
    ];
    assert_eq!(side.did(), typed);
    let (number, clock) = side.clocks.borrow()[1];
    ran_out(&side, TASK, number, clock);
    assert_eq!(side.did(), ["ends, wrote false, tell true"]);
    // The clock of a stop that is over changes nothing.
    ran_out(&side, TASK, number, Clock::LastTurn);
    assert!(side.did().is_empty());
}

#[test]
fn a_task_mid_turn_is_interrupted_before_it_is_asked() {
    let side = Side::with_a_task(State::Running);
    side.pressed(Way::Report);
    let interrupted = ["begun", "LastTurn", "typed \"\\u{1b}\"", "Settled"];
    assert_eq!(side.did(), interrupted);
    side.state.set(State::Waiting);
    let (number, clock) = side.clocks.borrow()[1];
    ran_out(&side, TASK, number, clock);
    assert_eq!(side.did(), ["typed \"report\"", "works again", "Unheard"]);
}

#[test]
fn a_task_that_takes_no_line_is_ended_as_it_stands() {
    let side = Side {
        takes_lines: false,
        ..Side::with_a_task(State::Waiting)
    };
    side.pressed(Way::Report);
    let ended = [
        "begun",
        "LastTurn",
        "typed \"report\"",
        "ends, wrote false, tell true",
    ];
    assert_eq!(side.did(), ended);
}

#[test]
fn close_now_types_nothing() {
    let side = Side::with_a_task(State::Running);
    side.pressed(Way::Now);
    assert_eq!(side.did(), ["ends, wrote false, tell true"]);
}
