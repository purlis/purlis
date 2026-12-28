// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! When a home stops relying on what its window gave it to mask. Each test begins with a word that
//! stands, so none passes for never having relied on it.

use super::*;

const WINDOW: u64 = 7;
const LIST: &str = "a list";

/// A window's word, the lines it was said after, and the moment it was said.
struct Relied {
    lines: Arc<Lines>,
    word: Arc<Word>,
    at: Instant,
}

impl Relied {
    /// The window on [`WINDOW`] holds the project and gave all it masks; `last` as it goes.
    fn on(last: bool) -> Self {
        let mut relied = Self {
            lines: Arc::default(),
            word: Arc::default(),
            at: Instant::now(),
        };
        relied.word.held_by(WINDOW, relied.at);
        relied.word.told_by(WINDOW);
        relied.said_again(WINDOW, last);
        assert!(relied.stands(), "it is relied on to begin with");
        relied
    }

    fn said_again(&mut self, link: u64, last: bool) {
        let said = Said {
            list: LIST.to_owned(),
            ended: self.lines.ended(),
            last,
        };
        self.word.says(link, said, self.at);
    }

    /// A line of the project that may hand a chat a value begins now.
    fn line(&self) -> Line {
        self.lines.begins(&self.word, false, self.at)
    }

    /// The window on `link` takes the project, and tells the home its chats.
    fn taken_by(&self, link: u64) {
        self.word.held_by(link, self.at);
        self.word.told_by(link);
    }

    fn stands(&self) -> bool {
        self.stands_after(Duration::ZERO)
    }

    fn stands_after(&self, passed: Duration) -> bool {
        self.word.stands(&self.lines, Some(LIST), self.at + passed)
    }
}

/// A window that gave all it masks, and went in good order.
fn closed() -> Relied {
    let relied = Relied::on(true);
    relied.word.let_go_by(WINDOW);
    assert!(relied.stands(), "it is relied on with the window gone");
    relied
}

#[test]
fn a_line_that_may_hand_a_value_ends_it_before_its_answer_goes_back() {
    let mut relied = Relied::on(false);
    let line = relied.line();
    assert!(!relied.stands(), "from before the window has it");
    // What the window reads as the line runs may not have the value yet.
    relied.said_again(WINDOW, false);
    assert!(!relied.stands());
    drop(line);
    assert!(!relied.stands(), "said before the line ended");
    relied.said_again(WINDOW, false);
    assert!(relied.stands(), "said after it");
}

#[test]
fn one_line_of_two_that_ended_is_not_both() {
    let mut relied = Relied::on(false);
    let (one, other) = (relied.line(), relied.line());
    drop(one);
    relied.said_again(WINDOW, false);
    assert!(!relied.stands());
    drop(other);
    relied.said_again(WINDOW, false);
    assert!(relied.stands());
}

#[test]
fn a_line_no_window_took_handed_nothing_over() {
    // With no window, and with one there that hears nothing just then.
    for relied in [closed(), Relied::on(false)] {
        let line = relied.line();
        assert!(!relied.stands());
        line.nobody_took_it();
        assert!(relied.stands());
    }
}

#[test]
fn a_chat_that_starts_ends_it_until_it_is_said_again() {
    let mut relied = Relied::on(false);
    relied.lines.a_chat_starts();
    assert!(!relied.stands());
    relied.said_again(WINDOW, false);
    assert!(relied.stands());
}

#[test]
fn a_value_this_process_could_not_keep_ends_it_for_good() {
    let mut relied = closed();
    relied.word.one_was_lost();
    assert!(!relied.stands());
    relied.taken_by(WINDOW + 1);
    relied.said_again(WINDOW + 1, false);
    assert!(!relied.stands(), "no window knows of it");
}

#[test]
fn what_one_project_lost_ends_no_other_projects_trust() {
    let mut relied = Relied::on(false);
    let other = Relied {
        lines: Arc::clone(&relied.lines),
        word: Arc::default(),
        at: relied.at,
    };
    other.word.one_was_lost();
    assert!(relied.stands());
    // A line of the other may hand on what this one's chats read too.
    drop(other.line());
    assert!(!relied.stands());
    relied.said_again(WINDOW, false);
    assert!(relied.stands());
}

#[test]
fn a_window_is_relied_on_only_while_it_is_the_only_one() {
    let mut relied = Relied::on(false);
    relied.word.held_by(WINDOW + 1, relied.at);
    relied.said_again(WINDOW, false);
    assert!(!relied.stands());
    relied.word.let_go_by(WINDOW + 1);
    assert!(relied.stands(), "it went, and no line went to it");
}

#[test]
fn a_line_two_windows_heard_is_known_to_neither() {
    let mut relied = Relied::on(false);
    relied.taken_by(WINDOW + 1);
    drop(relied.line());
    relied.word.let_go_by(WINDOW + 1);
    relied.said_again(WINDOW, false);
    assert!(!relied.stands(), "the other may have answered it");
}

#[test]
fn a_window_that_takes_the_project_as_a_line_is_handed_on_may_have_heard_it() {
    let edge = Duration::from_secs(5);
    for (after, stands) in [
        (Duration::ZERO, false),
        (edge, false),
        (edge + Duration::from_millis(1), true),
    ] {
        let mut relied = Relied::on(false);
        let line = relied.line();
        // It came long before it was handed on.
        relied.at += Duration::from_secs(60);
        line.handed_on(relied.at);
        relied.at += after;
        relied.taken_by(WINDOW + 1);
        drop(line);
        relied.word.let_go_by(WINDOW + 1);
        relied.said_again(WINDOW, false);
        assert_eq!(relied.stands(), stands, "{after:?} after it was handed on");
    }
}

#[test]
fn a_line_is_known_to_the_window_there_as_it_is_handed_on_and_not_as_it_came() {
    // It came with a window there, or with none, and a minute later another is there alone.
    for came_with_one in [true, false] {
        for tells in [true, false] {
            let mut relied = if came_with_one {
                Relied::on(false)
            } else {
                closed()
            };
            let line = relied.line();
            relied.at += Duration::from_secs(60);
            relied.word.let_go_by(WINDOW);
            relied.word.held_by(WINDOW + 1, relied.at);
            line.handed_on(relied.at);
            drop(line);
            if tells {
                relied.word.told_by(WINDOW + 1);
            }
            relied.word.let_go_by(WINDOW + 1);
            relied.taken_by(WINDOW + 2);
            relied.said_again(WINDOW + 2, false);
            assert_eq!(relied.stands(), tells, "with one there: {came_with_one}");
        }
    }
}

#[test]
fn a_line_that_only_waits_ends_it_as_its_answer_goes_back_and_not_before() {
    let mut relied = Relied::on(false);
    let line = relied.lines.begins(&relied.word, true, relied.at);
    line.handed_on(relied.at);
    assert!(relied.stands(), "it hands nothing over yet");

    line.answers_some();
    assert!(!relied.stands(), "words of its answer");
    relied.said_again(WINDOW, false);
    assert!(relied.stands(), "it waits on");

    drop(line);
    assert!(!relied.stands(), "its answer");
    relied.said_again(WINDOW, false);
    assert!(relied.stands());

    let unheard = relied.lines.begins(&relied.word, true, relied.at);
    unheard.nobody_took_it();
    assert!(relied.stands());
}

#[test]
fn words_of_an_answer_two_windows_may_have_given_are_known_to_neither() {
    let mut relied = Relied::on(false);
    relied.taken_by(WINDOW + 1);
    let line = relied.lines.begins(&relied.word, true, relied.at);
    line.handed_on(relied.at);
    line.answers_some();
    relied.word.let_go_by(WINDOW + 1);
    relied.said_again(WINDOW, false);
    assert!(!relied.stands());
}

#[test]
fn what_was_lost_stays_so_as_its_project_is_closed_and_opened_again() {
    let (root, other) = (Path::new("/one/project"), Path::new("/another"));
    let lines = Arc::<Lines>::default();
    let relied = |root: &Path| {
        let mut relied = Relied {
            lines: Arc::clone(&lines),
            word: lines.word_of(root),
            at: Instant::now(),
        };
        relied.taken_by(WINDOW);
        relied.said_again(WINDOW, false);
        relied
    };
    let first = relied(root);
    assert!(first.stands());
    first.word.one_was_lost();
    drop(first);
    assert!(!relied(root).stands());
    assert!(relied(other).stands());
}

#[test]
fn a_line_that_went_to_a_window_that_never_told_its_chats_is_known_to_none_that_does() {
    let relied = |tells: bool| {
        let mut relied = Relied::on(false);
        relied.word.let_go_by(WINDOW);
        relied.word.held_by(WINDOW + 1, relied.at);
        drop(relied.line());
        if tells {
            relied.word.told_by(WINDOW + 1);
        }
        relied.word.let_go_by(WINDOW + 1);
        relied.taken_by(WINDOW + 2);
        relied.said_again(WINDOW + 2, false);
        relied.stands()
    };
    assert!(!relied(false));
    assert!(relied(true), "one late to tell them is a window of the app");
}

#[test]
fn a_word_from_a_link_that_holds_nothing_is_not_taken() {
    let mut relied = Relied::on(false);
    relied.word.let_go_by(WINDOW);
    relied.said_again(WINDOW, true);
    assert!(!relied.stands());
}

#[test]
fn a_word_ends_as_more_of_the_masks_comes() {
    let mut relied = Relied::on(false);
    relied.word.ends();
    assert!(!relied.stands());
    relied.said_again(WINDOW, false);
    assert!(relied.stands());
}

#[test]
fn a_window_whose_link_drops_with_no_last_word_is_relied_on_no_more() {
    let relied = Relied::on(false);
    relied.word.let_go_by(WINDOW);
    assert!(!relied.stands());
}

#[test]
fn another_link_that_ends_changes_nothing() {
    let relied = Relied::on(false);
    relied.word.let_go_by(WINDOW + 1);
    assert!(relied.stands());
}

#[test]
fn a_window_that_is_there_says_it_again_or_is_relied_on_no_more() {
    let mut relied = Relied::on(false);
    assert!(relied.stands_after(A_WORD_STANDS_FOR));
    let late = A_WORD_STANDS_FOR + Duration::from_millis(1);
    assert!(!relied.stands_after(late));
    relied.at += late;
    relied.said_again(WINDOW, false);
    assert!(relied.stands());
}

#[test]
fn a_last_word_stands_however_long_no_window_is_there() {
    let relied = closed();
    assert!(relied.stands_after(Duration::from_secs(60 * 60 * 24)));
}

#[test]
fn a_last_word_ends_as_a_window_takes_the_project() {
    let mut relied = closed();
    relied.taken_by(WINDOW + 1);
    assert!(!relied.stands());
    relied.said_again(WINDOW + 1, false);
    assert!(relied.stands());
}

#[test]
fn a_word_of_a_list_the_home_does_not_hold_is_not_relied_on() {
    let relied = Relied::on(false);
    for held in [None, Some("another list")] {
        assert!(!relied.word.stands(&relied.lines, held, relied.at));
    }
}

#[test]
fn a_home_told_nothing_relies_on_nothing() {
    // One that stands beside it: this is not a home that never relies on any.
    let relied = Relied::on(false);
    assert!(!Word::default().stands(&relied.lines, Some(LIST), relied.at));
}

#[test]
fn a_vault_read_or_word_from_another_chat_may_hand_a_value_and_a_list_of_names_does_not() {
    let ask = |json: serde_json::Value| serde_json::from_value::<Ask>(json).unwrap();
    let read = ask(serde_json::json!({"vault_value_read": {"chat": 3, "value": "q7z9"}}));
    assert!(may_hand_a_value(&read));
    let task = crate::dispatched::Asked {
        chat: 3,
        what: crate::dispatched::What::Read { of: 4 },
    };
    assert!(may_hand_a_value(&Ask::Task(Box::new(task))));
    let names = ask(serde_json::json!({"keys": {"chat": 3, "vault": "one"}}));
    assert!(!may_hand_a_value(&names));
}

#[test]
fn only_a_wait_for_a_task_or_for_an_answer_does_nothing_before_it_is_answered() {
    let task = |what| Ask::Task(Box::new(crate::dispatched::Asked { chat: 3, what }));
    let waits = What::Wait {
        of: 4,
        within_secs: 60,
    };
    assert!(only_waits(&task(waits)));
    assert!(only_waits(&task(What::AwaitAnswer { within_secs: 60 })));
    assert!(!only_waits(&task(What::Read { of: 4 })));
    assert!(!only_waits(&task(What::FromThePerson)));
}
