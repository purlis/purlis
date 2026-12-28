// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A window and its project's home, each with its own half of the code and no link between them but
//! the calls a link would carry.

use std::cell::{Cell, RefCell};

use purlis_host::Decider as _;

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
    reads: Reads,
    gives: Gives,
    /// How many parts of a list the home was sent.
    parts: Cell<usize>,
    /// What was sent, in order.
    sent: RefCell<Vec<&'static str>>,
}

impl Both {
    /// A window that told its home of [`CHAT`], and has given it nothing yet.
    fn linked() -> Self {
        Self::linked_with_room_for(1024)
    }

    /// [`Self::linked`], to a home that looks for `most` digests at most.
    fn linked_with_room_for(most: usize) -> Self {
        let root = tempfile::tempdir().unwrap();
        let home = Home::of_the_app_with_room_for(root.path(), most);
        home.held_by(WINDOW);
        let mut both = Self {
            _root: root,
            home,
            reads: Reads::default(),
            gives: Gives::default(),
            parts: Cell::new(0),
            sent: RefCell::default(),
        };
        both.tells_its_chat();
        both
    }

    fn its_chat() -> Telling {
        Telling {
            whole: true,
            chats: vec![ChatFacts {
                chat: CHAT,
                masks_know: true,
                ..ChatFacts::default()
            }],
            ..Telling::default()
        }
    }

    fn tells_its_chat(&mut self) {
        let holds = self.home.keep(WINDOW, Self::its_chat());
        self.gives.home_said(&holds.expect("it is taken"));
    }

    fn says(&mut self) -> Result<bool, String> {
        self.says_with(Telling::default(), &|_| {})
    }

    /// Tells the home `facts`, with `looks` called after each thing the home was sent.
    fn says_with(&mut self, facts: Telling, looks: &dyn Fn(&Home)) -> Result<bool, String> {
        let ended = self.gives.ended();
        let said = self
            .gives
            .says(ended, facts, &self.reads, &|telling, part| {
                let what = match (&part, telling.word.is_some(), telling.chats.is_empty()) {
                    (Some(_), _, _) => "a part",
                    (None, true, false) => "facts and word",
                    (None, true, true) => "word",
                    (None, false, _) => "facts",
                };
                self.sent.borrow_mut().push(what);
                let holds = self.home.keep(WINDOW, telling)?;
                if let Some(part) = part {
                    self.parts.set(self.parts.get() + 1);
                    self.home.takes_masks(WINDOW, part)?;
                }
                looks(&self.home);
                Ok(holds)
            });
        said.map(|(_, again)| again)
    }

    /// Whether the home relies on its masks for [`CHAT`].
    fn relied_on(&self) -> bool {
        relies(&self.home)
    }
}

fn relies(home: &Home) -> bool {
    let facts = home.chat(CHAT).expect("the home has it");
    let facts: ChatFacts = serde_json::from_value(facts).unwrap();
    facts.masks_know
}

#[test]
fn the_masks_are_given_before_the_facts_and_those_with_the_word_in_one_telling() {
    let mut both = Both::linked();
    both.says().unwrap();
    assert!(both.relied_on(), "it is relied on as it learns more");
    let more = "gives-what-opened-late-Ns5";
    both.reads.values.borrow_mut().push(more);
    both.sent.borrow_mut().clear();
    let early = Cell::new(false);

    let looks = |home: &Home| {
        early.set(early.get() || (relies(home) && !seen::holds(more)));
    };
    both.says_with(Both::its_chat(), &looks).unwrap();

    assert_eq!(*both.sent.borrow(), ["a part", "facts and word"]);
    assert!(
        !early.get(),
        "never relied on before the home had the value"
    );
    assert!(both.relied_on());
}

#[test]
fn a_part_that_came_or_was_refused_ends_what_was_said_before_it() {
    let both = |gives: &dyn Fn(&Home) -> bool| {
        let mut both = Both::linked();
        both.says().unwrap();
        assert!(both.relied_on());
        let taken = gives(&both.home);
        assert!(!both.relied_on());
        taken
    };
    let more = window("a-window-gives", &["gives-one-part-alone-Pt6"], &[]);
    let whole = more.as_a_list(None).parts.remove(0);
    let onto_none = more
        .as_a_list(Some("no such list".to_owned()))
        .parts
        .remove(0);
    assert!(both(&|home| home.takes_masks(WINDOW, &whole).is_ok()));
    assert!(!both(&|home| home.takes_masks(WINDOW, &onto_none).is_ok()));
}

/// A window tells all of it anew where a telling failed, and by then has let go of some.
#[test]
fn what_a_list_told_anew_leaves_out_is_looked_for_still_and_ends_trust_only_where_there_is_no_room()
{
    let (kept, let_go) = ("gives-one-it-keeps-Rv7", "gives-one-it-lets-go-of-Rv8");
    let digests = |values: &[&str]| -> usize {
        let list = window("a-window-gives", values, &[]).as_a_list(None);
        list.parts.iter().map(Part::digests).sum()
    };
    let anew = |most: usize| {
        let mut both = Both::linked_with_room_for(most);
        both.reads.values.borrow_mut().extend([let_go]);
        both.says().unwrap();
        assert!(both.relied_on());
        both.gives = Gives::default();
        both.tells_its_chat();
        *both.reads.values.borrow_mut() = vec![kept];
        both.says().unwrap();
        both
    };
    let all = digests(&[kept, let_go]);

    let both = anew(all);
    assert!(both.relied_on());
    assert!(seen::holds(kept) && seen::holds(let_go));
    drop(both);

    let mut both = anew(all - 1);
    assert!(!both.relied_on());
    assert!(seen::holds(kept));
    both.says().unwrap();
    assert!(!both.relied_on(), "nor once it is said again");
}

#[test]
fn a_window_with_nothing_new_to_say_tells_its_word_alone_and_none_where_no_masks_are_taken() {
    let mut both = Both::linked();
    both.says().unwrap();
    both.sent.borrow_mut().clear();
    both.says().unwrap();
    assert_eq!(*both.sent.borrow(), ["word"]);

    both.home = Home::of(both._root.path());
    both.tells_its_chat();
    both.sent.borrow_mut().clear();
    both.says().unwrap();
    assert!(both.sent.borrow().is_empty());
}

#[test]
fn a_full_part_fits_in_a_frame_of_the_control_lane() {
    // One value whose every run of bytes is another, so its digests fill more than one part.
    let long: String = (0..4000_u64)
        .map(|at| format!("{:08x}", (at + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32))
        .collect();
    let list = window("a-window-gives", &[], &[&long]).as_a_list(None);
    assert!(list.parts.len() > 1, "{}", list.parts.len());
    let part = serde_json::to_string(&list.parts[0]).unwrap();
    let command = purlis_session_protocol::session::Command::TellHome {
        project: "01J9PRJCT00000000000000000".to_owned(),
        facts: serde_json::to_value(Telling::default()).unwrap(),
        masks: Some(purlis_session_protocol::session::GivenMasks::new(part)),
    };
    let sent = serde_json::to_vec(&command).unwrap().len();
    let most = purlis_session_protocol::link::MOST_CONTROL_FRAME_BYTES;
    assert!(
        sent * 2 < most,
        "{sent} of {most} bytes, with room for its envelope"
    );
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
    drop(both.home.a_value_may_go(false));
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
