// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A window and its project's home, each with its own half of the code and no link between them but
//! the calls a link would carry.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use purlis_host::Decider as _;

use super::super::word::Lines;
use super::super::{ChatFacts, Home};
use super::*;
use crate::secrets::seen::given::window;

const WINDOW: u64 = 1;
const CHAT: u32 = 3;

/// A window that read some values, each reading a new generation.
#[derive(Default)]
struct Reads {
    values: RefCell<Vec<&'static str>>,
    could_not_keep_one: Cell<bool>,
}

impl Known for Reads {
    fn generation(&self) -> u64 {
        self.values.borrow().len() as u64 + u64::from(self.could_not_keep_one.get()) * 100
    }

    fn masks(&self) -> Option<Masks> {
        (!self.could_not_keep_one.get())
            .then(|| window("a-window-gives", &self.values.borrow(), &[]))
    }
}

struct Both {
    _root: tempfile::TempDir,
    home: Home,
    lines: Arc<Lines>,
    reads: Reads,
    gives: Gives,
    /// How many parts of a list the home was sent.
    parts: Cell<usize>,
}

impl Both {
    /// A window that told its home of [`CHAT`], and has given it nothing yet.
    fn linked() -> Self {
        let root = tempfile::tempdir().unwrap();
        let lines: Arc<Lines> = Arc::default();
        let home = Home::of_the_app(root.path(), Arc::clone(&lines));
        home.held_by(WINDOW);
        let mut both = Self {
            _root: root,
            home,
            lines,
            reads: Reads::default(),
            gives: Gives::default(),
            parts: Cell::new(0),
        };
        both.tells_its_chat();
        both
    }

    fn tells_its_chat(&mut self) {
        let telling = Telling {
            whole: true,
            chats: vec![ChatFacts {
                chat: CHAT,
                masks_know: true,
                ..ChatFacts::default()
            }],
            ..Telling::default()
        };
        let holds = self.home.keep(WINDOW, telling).expect("it is taken");
        self.gives.home_said(&holds);
    }

    fn says(&mut self) -> Result<bool, String> {
        let ended = self.gives.ended();
        self.gives.says(ended, &self.reads, &|telling, part| {
            let holds = self.home.keep(WINDOW, telling)?;
            if let Some(part) = part {
                self.parts.set(self.parts.get() + 1);
                self.home.takes_masks(WINDOW, part)?;
            }
            Ok(holds)
        })
    }

    /// Whether the home relies on its masks for [`CHAT`].
    fn relied_on(&self) -> bool {
        let facts = self.home.chat(CHAT).expect("the home has it");
        let facts: ChatFacts = serde_json::from_value(facts).unwrap();
        facts.masks_know
    }
}

#[test]
fn a_home_relies_on_its_masks_once_the_window_gave_it_all_and_said_so() {
    let mut both = Both::linked();
    let value = "gives-a-value-the-window-read-Kp1";
    both.reads.values.borrow_mut().push(value);
    assert!(!both.relied_on());
    assert!(!seen::holds(value));

    assert_eq!(both.says(), Ok(false));

    assert!(both.relied_on());
    assert!(seen::holds(value), "the home looks for it");
}

#[test]
fn a_window_that_learned_nothing_more_gives_nothing_again_and_one_that_did_gives_that() {
    let mut both = Both::linked();
    both.reads
        .values
        .borrow_mut()
        .push("gives-the-first-value-Lq2");
    both.says().unwrap();
    assert_eq!(both.parts.get(), 1);
    both.says().unwrap();
    assert_eq!(both.parts.get(), 1, "its word alone");

    let more = "gives-the-second-value-Lq3";
    both.reads.values.borrow_mut().push(more);
    both.says().unwrap();

    assert_eq!(both.parts.get(), 2);
    assert!(seen::holds(more) && seen::holds("gives-the-first-value-Lq2"));
    assert!(both.relied_on());
}

#[test]
fn a_line_that_ended_since_the_window_last_heard_has_it_say_so_again_at_once() {
    let mut both = Both::linked();
    both.says().unwrap();
    drop(both.lines.begins());
    assert!(!both.relied_on());

    assert_eq!(both.says(), Ok(true), "it said how many had ended before");
    assert!(!both.relied_on());
    assert_eq!(both.says(), Ok(false));
    assert!(both.relied_on());
}

#[test]
fn a_window_that_could_not_keep_a_value_says_nothing() {
    let mut both = Both::linked();
    both.reads.could_not_keep_one.set(true);
    assert_eq!(both.says(), Ok(false));
    assert!(!both.relied_on());
    both.reads.could_not_keep_one.set(false);
    both.says().unwrap();
    assert!(both.relied_on(), "it is the window that said nothing");
}

#[test]
fn a_home_that_takes_no_masks_is_given_none() {
    let mut both = Both::linked();
    both.home = Home::of(both._root.path());
    both.tells_its_chat();
    both.reads.values.borrow_mut().push("gives-to-no-home-Mr4");

    assert_eq!(both.says(), Ok(false));

    assert_eq!(both.parts.get(), 0);
    assert!(!both.relied_on());
}
