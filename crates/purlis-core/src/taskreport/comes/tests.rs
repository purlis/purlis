// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::super::tests::{DONE, ITS_LAST_TURN, NO_STOP, from};
use super::*;
use crate::active::Place;
use crate::handback::{Branch, Outcome};

const CANCELLING: Stop = Stop {
    stopping: false,
    asked_for_it: true,
    cancelling: true,
};

fn known() -> Known {
    Known {
        cancelled: false,
        record: Some("workspaces/alpha/sessions/1.md".to_owned()),
        stepped_in: true,
        came_out_blocked: false,
        branch: Some(Branch {
            name: "check-prod".to_owned(),
            repo: "app".to_owned(),
            home: None,
        }),
    }
}

/// The chat dispatched as `from`, whose asking chat reads what it is left.
fn at(from: &HandedFrom, stop: Stop) -> Standing<'_> {
    Standing {
        from,
        asker_reads: true,
        stop,
        limit: None,
        known: known(),
    }
}

fn saying(outcome: Outcome) -> TaskReport {
    TaskReport { outcome, ..DONE }
}

fn report(said: &TaskReport) -> Word<'_> {
    Word::Report {
        summary: " The rollout is healthy. ",
        said: Some(said),
        below: vec!["check staging".to_owned()],
        starts: None,
    }
}

const LAST: Word<'static> = Word::LastMessage {
    last: Some("Shall I go on?"),
    of_a_fix: false,
};

const ENDED: Word<'static> = Word::Ended {
    text: handback::UNREPORTED,
};

fn stopped_by_the_person(tell: bool) -> Word<'static> {
    Word::Stopped {
        wrote: false,
        tell,
        below: vec!["check staging".to_owned()],
    }
}

/// What `word` comes to, where it comes to something.
fn comes(at: Standing<'_>, word: Word<'_>) -> Comes {
    comes_to(at, word).unwrap().unwrap()
}

#[test]
fn a_task_s_report_goes_to_the_chat_that_asked_and_ends_its_record() {
    let from = from(Mode::Task, Owed::Due);

    let comes = comes(at(&from, NO_STOP), report(&DONE));

    let says = comes.says.clone().unwrap();
    assert_eq!(says.goes, Goes::ToTheAsker);
    assert_eq!(says.summary, "The rollout is healthy.");
    assert_eq!(says.task.unwrap().branch, known().branch);
    assert_eq!(
        (says.stopped, says.flags, says.kept_for),
        (None, None, None)
    );
    assert!(!says.again && !says.waits);
    assert_eq!(comes.owes, Some(Owed::Sent));
    assert_eq!(
        comes.record,
        Some(Recorded {
            lands: Lands::AsItsEnd,
            outcome: dispatchrecord::Outcome::Done,
            text: "The rollout is healthy.".to_owned(),
            changed: None,
            by: None,
            way: None,
        })
    );
    assert_eq!(comes.tells, Some(3));
}

#[test]
fn a_blocked_report_flags_the_chat_that_asked_and_leaves_the_task_one_more() {
    let from = from(Mode::Task, Owed::Due);

    let comes = comes(at(&from, NO_STOP), report(&saying(Outcome::Blocked)));

    assert_eq!(comes.owes, Some(Owed::Again));
    let flagged = comes
        .says
        .unwrap()
        .flags
        .unwrap()
        .named("d1", "check prod", 7);
    assert_eq!(
        flagged,
        FailedTask::new(
            "d1",
            "check prod",
            HowFailed::Failed,
            "The rollout is healthy."
        )
        .of_open_chat(7)
    );
}

#[test]
fn a_later_report_takes_the_place_of_the_one_before() {
    let from = from(Mode::Task, Owed::Again);

    let comes = comes(at(&from, NO_STOP), report(&DONE));

    assert!(comes.says.unwrap().again);
    assert_eq!(comes.record.unwrap().lands, Lands::OnceMore);
    assert_eq!(comes.owes, Some(Owed::Sent));
}

#[test]
fn a_report_while_a_task_waits_on_its_request_leaves_what_it_owes_as_it_was() {
    let from = from(Mode::Task, Owed::Waiting { request: 7 });

    let comes = comes(at(&from, NO_STOP), report(&saying(Outcome::Blocked)));

    assert_eq!(comes.owes, None);
    assert_eq!(comes.record.unwrap().lands, Lands::WhileItWaits);
    let says = comes.says.unwrap();
    assert!(says.again && says.waits);
}

#[test]
fn a_cancelled_task_s_one_report_is_an_ordinary_report_that_says_cancelled() {
    for owed in [Owed::Due, Owed::Waiting { request: 7 }] {
        let from = from(Mode::Task, owed);
        let at = Standing {
            known: Known {
                cancelled: true,
                ..known()
            },
            ..at(&from, CANCELLING)
        };

        let comes = comes(at, report(&DONE));

        assert!(!comes.last_words, "{owed:?}");
        assert_eq!(comes.owes, Some(Owed::Sent), "{owed:?}");
        let record = comes.record.unwrap();
        assert_eq!(record.outcome, dispatchrecord::Outcome::Cancelled);
        assert_eq!((record.lands, record.by), (Lands::AsItsEnd, None));
        assert_eq!(comes.says.unwrap().stopped, None, "{owed:?}");
    }
}

#[test]
fn a_report_its_stop_asked_for_is_the_stop_s_and_flags_nobody() {
    let from = from(Mode::Task, Owed::Due);

    let comes = comes(at(&from, ITS_LAST_TURN), report(&saying(Outcome::Blocked)));

    assert!(comes.last_words);
    assert_eq!(comes.owes, Some(Owed::Sent));
    let record = comes.record.unwrap();
    assert_eq!(
        (record.by, record.way),
        (Some(EndedBy::Person), Some(EndedWay::Stopped))
    );
    let says = comes.says.unwrap();
    assert_eq!(says.flags, None);
    assert_eq!(says.stopped.unwrap().below, ["check staging"]);
}

#[test]
fn a_handed_off_chat_s_last_report_is_its_words_alone_and_wakes_nobody() {
    let from = from(Mode::Handoff, Owed::Nothing);

    let comes = comes(at(&from, ITS_LAST_TURN), report(&saying(Outcome::Blocked)));

    let says = comes.says.unwrap();
    assert_eq!((says.task, says.stopped, says.flags), (None, None, None));
    assert_eq!(
        comes.record.unwrap().outcome,
        dispatchrecord::Outcome::Blocked
    );
    assert_eq!(comes.tells, None);
}

#[test]
fn a_report_that_is_not_taken_comes_to_a_refusal_before_its_words_are_read() {
    let from = from(Mode::Task, Owed::Sent);
    let empty = Word::Report {
        summary: " ",
        said: Some(&DONE),
        below: Vec::new(),
        starts: None,
    };

    assert_eq!(
        comes_to(at(&from, NO_STOP), empty).unwrap_err(),
        taken(&from, Some(&DONE), NO_STOP).unwrap_err()
    );
}

#[test]
fn a_report_whose_asker_has_gone_is_kept_and_its_chat_needs_the_person_unless_it_ends() {
    let task = from(Mode::Task, Owed::Due);
    let persons = HandedFrom {
        by_person: true,
        ..task.clone()
    };
    let gone = |from| Standing {
        asker_reads: false,
        ..at(from, NO_STOP)
    };

    for (from, goes, kept_for) in [
        (&task, Goes::ToItsWorkspace, Place::PLANE_ROOT),
        (&persons, Goes::ToThePerson, "the person"),
    ] {
        let failed = saying(Outcome::Failed);
        let comes = comes(gone(from), report(&failed));

        assert_eq!(comes.tells, None);
        assert_eq!(comes.shown(false), Shown::NeedsThePerson);
        assert_eq!(comes.shown(true), Shown::Reported);
        assert_eq!(
            comes.answer("steward 3".to_owned(), true),
            Answer::Finished {
                to: "steward 3".to_owned(),
                kept_for: Some(kept_for.to_owned()),
            }
        );
        let says = comes.says.unwrap();
        assert_eq!((says.goes, says.flags), (goes, None));
    }
}

#[test]
fn a_stopped_chat_s_last_report_that_reached_no_chat_leaves_it_shown_as_it_was() {
    let from = from(Mode::Task, Owed::Due);
    let gone = Standing {
        asker_reads: false,
        ..at(&from, ITS_LAST_TURN)
    };

    assert_eq!(comes(gone, report(&DONE)).shown(false), Shown::AsItWas);
}

#[test]
fn a_chat_that_reported_is_answered_as_finished_only_where_it_ends() {
    let from = from(Mode::Task, Owed::Due);
    let comes = comes(at(&from, NO_STOP), report(&DONE));

    assert_eq!(comes.shown(false), Shown::Reported);
    assert_eq!(
        comes.answer("steward 3".to_owned(), false),
        Answer::Reported {
            to: "steward 3".to_owned(),
            kept_for: None,
        }
    );
}

#[test]
fn a_last_message_is_sent_for_a_task_that_owes_and_leaves_it_one_report_more() {
    let from = from(Mode::Task, Owed::Due);

    let comes = comes(at(&from, NO_STOP), LAST);

    assert_eq!(comes.owes, Some(Owed::Again));
    assert_eq!(comes.tells, Some(3));
    let record = comes.record.unwrap();
    assert_eq!(record.outcome, dispatchrecord::Outcome::LastMessage);
    assert_eq!(record.text, "Shall I go on?");
    let task = comes.says.unwrap().task.unwrap();
    assert!(task.stepped_in);
    assert_eq!(task.branch, known().branch);
}

#[test]
fn a_turn_that_said_nothing_is_sent_as_that() {
    let from = from(Mode::Task, Owed::Due);
    let silent = Word::LastMessage {
        last: None,
        of_a_fix: false,
    };

    assert_eq!(
        comes(at(&from, NO_STOP), silent).record.unwrap().text,
        handback::NOTHING_SAID
    );
}

#[test]
fn a_last_message_is_not_sent_where_a_stop_a_cancel_or_a_report_settles_it() {
    let due = from(Mode::Task, Owed::Due);
    let stopping = Stop {
        stopping: true,
        ..NO_STOP
    };
    for stop in [stopping, CANCELLING] {
        assert_eq!(comes_to(at(&due, stop), LAST), Ok(None), "{stop:?}");
    }
    for owed in [Owed::Sent, Owed::Again, Owed::Failed, Owed::Nothing] {
        let settled = from(Mode::Task, owed);
        assert_eq!(comes_to(at(&settled, NO_STOP), LAST), Ok(None), "{owed:?}");
    }
}

#[test]
fn a_waiting_task_s_last_message_is_sent_only_of_a_fix_and_it_goes_on_waiting() {
    let waiting = from(Mode::Task, Owed::Waiting { request: 7 });
    assert_eq!(comes_to(at(&waiting, NO_STOP), LAST), Ok(None));
    let of_a_fix = Word::LastMessage {
        last: Some("Fixed."),
        of_a_fix: true,
    };

    let comes = comes(at(&waiting, NO_STOP), of_a_fix);

    assert_eq!(comes.owes, None);
    assert_eq!(comes.record.unwrap().lands, Lands::WhileItWaits);
}

#[test]
fn a_program_s_end_is_said_once_and_flags_the_chat_that_asked_with_no_reason() {
    let due = from(Mode::Task, Owed::Due);

    let comes = comes(at(&due, NO_STOP), ENDED);

    assert_eq!(comes.owes, Some(Owed::Failed));
    let record = comes.record.unwrap();
    assert_eq!(record.outcome, dispatchrecord::Outcome::Failed);
    assert_eq!((record.by, record.way), (Some(EndedBy::Unreported), None));
    assert_eq!(
        comes
            .says
            .unwrap()
            .flags
            .unwrap()
            .named("d1", "check prod", 7),
        FailedTask::new("d1", "check prod", HowFailed::Unreported, "")
    );
    for owed in [Owed::Sent, Owed::Again, Owed::Failed, Owed::Nothing] {
        let settled = from(Mode::Task, owed);
        assert_eq!(comes_to(at(&settled, NO_STOP), ENDED), Ok(None), "{owed:?}");
    }
}

#[test]
fn a_cancelled_task_s_end_is_left_to_its_cancel_and_a_handoff_s_to_nobody() {
    let due = from(Mode::Task, Owed::Due);
    let handed = from(Mode::Handoff, Owed::Due);

    assert_eq!(comes_to(at(&due, CANCELLING), ENDED), Ok(None));
    assert_eq!(comes_to(at(&handed, NO_STOP), ENDED), Ok(None));
}

#[test]
fn a_stop_with_no_report_settles_a_task_whether_or_not_the_chat_that_asked_is_told() {
    let due = from(Mode::Task, Owed::Due);

    for tell in [true, false] {
        let comes = comes(at(&due, NO_STOP), stopped_by_the_person(tell));

        assert_eq!(comes.says.is_some(), tell);
        assert_eq!(comes.owes, Some(Owed::Failed));
        let record = comes.record.unwrap();
        assert_eq!(record.outcome, dispatchrecord::Outcome::Stopped);
        assert_eq!(record.text, handback::CLOSED);
        assert_eq!(
            (record.by, record.way),
            (Some(EndedBy::Person), Some(EndedWay::Closed))
        );
    }
}

#[test]
fn a_stop_says_nothing_more_of_a_task_settled_before_it() {
    for owed in [Owed::Sent, Owed::Again, Owed::Failed, Owed::Nothing] {
        let settled = from(Mode::Task, owed);
        assert_eq!(
            comes_to(at(&settled, NO_STOP), stopped_by_the_person(true)),
            Ok(None),
            "{owed:?}"
        );
    }
}

#[test]
fn a_stopped_handoff_is_told_of_and_settles_nothing() {
    let handed = from(Mode::Handoff, Owed::Nothing);

    let comes = comes(at(&handed, NO_STOP), stopped_by_the_person(true));

    assert!(comes.says.unwrap().stopped.is_some());
    assert_eq!((comes.owes, comes.record), (None, None));
}

/// #10659: the wait starts with the task's first report, which says it is no later one.
#[test]
fn a_first_done_report_starts_the_wait_on_the_open_request_and_no_other_report_does() {
    fn starting(said: &TaskReport) -> Word<'_> {
        Word::Report {
            summary: "Built.",
            said: Some(said),
            below: Vec::new(),
            starts: Some(12),
        }
    }
    let due = from(Mode::Task, Owed::Due);

    let first = comes(at(&due, NO_STOP), starting(&DONE));

    assert_eq!(first.owes, Some(Owed::Waiting { request: 12 }));
    let says = first.says.unwrap();
    assert!(says.waits && !says.again);
    assert_eq!(first.record.unwrap().lands, Lands::WhileItWaits);

    // One that came out blocked, one that had reported before, and one being cancelled.
    let blocked = saying(Outcome::Blocked);
    let again = from(Mode::Task, Owed::Again);
    let cancelling = Stop {
        cancelling: true,
        ..NO_STOP
    };
    for (from, stop, said, owes) in [
        (&due, NO_STOP, &blocked, Owed::Again),
        (&again, NO_STOP, &DONE, Owed::Sent),
        (&due, cancelling, &DONE, Owed::Sent),
    ] {
        let comes = comes(at(from, stop), starting(said));
        assert_eq!(comes.owes, Some(owes));
        assert!(!comes.says.unwrap().waits);
        assert_ne!(comes.record.unwrap().lands, Lands::WhileItWaits);
    }
}

/// #11059: a task whose report came out blocked may still report `done`, and waits from there as
/// any other does. It was told of before, so what is said now takes that one's place.
#[test]
fn a_done_report_after_a_blocked_one_starts_the_wait_on_the_open_request() {
    let again = from(Mode::Task, Owed::Again);
    let after_a_blocked_one = |stop| Standing {
        known: Known {
            came_out_blocked: true,
            ..known()
        },
        ..at(&again, stop)
    };
    let starting = |said| Word::Report {
        summary: "Built.",
        said: Some(said),
        below: Vec::new(),
        starts: Some(12),
    };

    let done = comes(after_a_blocked_one(NO_STOP), starting(&DONE));

    assert_eq!(done.owes, Some(Owed::Waiting { request: 12 }));
    let says = done.says.unwrap();
    assert!(says.waits && says.again);
    assert_eq!(done.record.unwrap().lands, Lands::WhileItWaits);

    let blocked = saying(Outcome::Blocked);
    let still = comes(after_a_blocked_one(NO_STOP), starting(&blocked));
    assert_eq!(still.owes, Some(Owed::Again));
    assert_eq!(still.record.unwrap().lands, Lands::OnceMore);
    let cancelled = comes(after_a_blocked_one(CANCELLING), starting(&DONE));
    assert_eq!(cancelled.owes, Some(Owed::Sent));
}
