// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::handback::Outcome;

pub(super) fn from(mode: Mode, report: Owed) -> HandedFrom {
    HandedFrom {
        chat: 3,
        id: None,
        name: "steward 3".to_owned(),
        workspace: Place::PlaneRoot,
        report,
        mode,
        depth: 1,
        root: None,
        above: None,
        by_person: false,
        long: false,
        policy: None,
    }
}

pub(super) const DONE: TaskReport = TaskReport {
    outcome: Outcome::Done,
    changed: None,
};

pub(super) const NO_STOP: Stop = Stop {
    stopping: false,
    asked_for_it: false,
    cancelling: false,
};

/// The person is stopping it, and it is sending the one report that stop asked for.
pub(super) const ITS_LAST_TURN: Stop = Stop {
    stopping: true,
    asked_for_it: true,
    cancelling: false,
};

fn said(mode: Mode, report: Owed, stop: Stop) -> Result<bool, String> {
    taken(&from(mode, report), Some(&DONE), stop).map(|taken| taken.last_words)
}

#[test]
fn a_task_that_owes_its_report_sends_it() {
    assert_eq!(said(Mode::Task, Owed::Due, NO_STOP), Ok(false));
}

#[test]
fn a_task_that_reported_sends_no_second_report() {
    assert_eq!(
        said(Mode::Task, Owed::Sent, NO_STOP),
        Err(
            "this chat has already reported to 'steward 3', and a dispatched task gets one \
             report — already reported"
                .to_owned()
        )
    );
}

#[test]
fn a_task_purlis_reported_for_sends_none_after_it() {
    assert_eq!(
        said(Mode::Task, Owed::Failed, NO_STOP),
        Err(
            "purlis already told 'steward 3' that this chat ended without a report, and a task \
             gets one report — already reported. Say what you found to the person instead"
                .to_owned()
        )
    );
}

#[test]
fn a_task_nobody_waits_on_is_told_so() {
    assert_eq!(
        said(Mode::Task, Owed::Nothing, NO_STOP),
        Err("'steward 3' is not waiting on a report from this chat".to_owned())
    );
}

#[test]
fn a_task_kept_open_or_waiting_on_its_request_reports_again_until_it_is_stopped() {
    for owed in [Owed::Again, Owed::Waiting { request: 7 }] {
        assert_eq!(said(Mode::Task, owed, NO_STOP), Ok(false), "{owed:?}");
        assert!(said(Mode::Task, owed, ITS_LAST_TURN).is_err(), "{owed:?}");
    }
}

#[test]
fn a_stop_takes_a_task_s_report_as_its_own_only_while_one_is_owed() {
    assert_eq!(said(Mode::Task, Owed::Due, ITS_LAST_TURN), Ok(true));
    assert!(said(Mode::Task, Owed::Sent, ITS_LAST_TURN).is_err());
}

#[test]
fn a_chat_handed_its_work_reports_only_in_its_stop_s_one_turn() {
    for owed in [Owed::Nothing, Owed::Due, Owed::Sent] {
        assert_eq!(
            said(Mode::Handoff, owed, NO_STOP),
            Err(
                "this chat was handed its work, and a handoff owes no report, so 'steward 3' is \
                 not waiting on one. Say what you found to the person instead"
                    .to_owned()
            ),
            "{owed:?}"
        );
        assert_eq!(
            said(Mode::Handoff, owed, ITS_LAST_TURN),
            Ok(true),
            "{owed:?}"
        );
    }
}

#[test]
fn a_report_that_does_not_say_how_the_work_ended_is_told_the_command_that_does() {
    let why = taken(&from(Mode::Task, Owed::Due), None, NO_STOP).unwrap_err();

    assert_eq!(
        why,
        "this chat owes 'steward 3' a report, and a report says how the work ended. Send it with \
         `purlis dispatch report --outcome done \"<what you did and found>\"`, or --outcome \
         blocked or failed"
    );
}

/// What a holder knows of a task the chat that asked has cancelled.
fn cancelled() -> Known {
    Known {
        cancelled: true,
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

fn changing(changed: &str) -> TaskReport {
    TaskReport {
        outcome: Outcome::Done,
        changed: Some(changed.to_owned()),
    }
}

#[test]
fn a_task_says_only_what_changed_and_the_rest_is_its_holder_s_word() {
    let from = HandedFrom {
        by_person: true,
        ..from(Mode::Task, Owed::Due)
    };

    let part = task_part(&from, &changing("  pushed to main \n"), cancelled()).unwrap();

    assert_eq!(part.changed.as_deref(), Some("pushed to main"));
    assert_eq!(part.outcome, Outcome::Cancelled);
    assert_eq!(part.record, cancelled().record);
    assert_eq!(part.branch, cancelled().branch);
    assert!(part.stepped_in && part.by_person && !part.unreported);
}

#[test]
fn what_changed_is_held_to_the_rule_a_report_is() {
    let from = from(Mode::Task, Owed::Due);

    for (changed, why) in [
        (" ".to_owned(), crate::handoff::BadReport::Empty),
        (
            "a\u{202e}b".to_owned(),
            crate::handoff::BadReport::Undrawable,
        ),
    ] {
        assert_eq!(
            task_part(&from, &changing(&changed), cancelled()),
            Err(why.say())
        );
    }
}

#[test]
fn a_stop_s_report_says_whose_task_it_was_what_went_with_it_and_at_which_limit() {
    let from = HandedFrom {
        by_person: true,
        ..from(Mode::Task, Owed::Due)
    };
    let limit = Some(Reached::Above { limit: 30 });

    assert_eq!(
        stopped_reporting(&from, vec!["check staging".to_owned()], limit),
        Stopped {
            wrote: true,
            task: true,
            by_person: true,
            below: vec!["check staging".to_owned()],
            limit,
            ..Stopped::default()
        }
    );
}

#[test]
fn only_a_task_that_waits_on_a_request_goes_on_waiting_until_it_is_cancelled() {
    let waiting = from(Mode::Task, Owed::Waiting { request: 7 });

    assert!(goes_on_waiting(&waiting, false));
    assert!(!goes_on_waiting(&waiting, true));
    assert!(!goes_on_waiting(&from(Mode::Task, Owed::Due), false));
}

#[test]
fn a_report_ends_its_record_unless_it_waits_or_the_record_had_ended() {
    let waiting = from(Mode::Task, Owed::Waiting { request: 7 });

    assert_eq!(lands(&waiting, true), Lands::WhileItWaits);
    // Cancelled as it waited: this report is its last.
    assert_eq!(lands(&waiting, false), Lands::AsItsEnd);
    assert_eq!(
        lands(&from(Mode::Task, Owed::Again), false),
        Lands::OnceMore
    );
    assert_eq!(lands(&from(Mode::Task, Owed::Due), false), Lands::AsItsEnd);
}

#[test]
fn a_report_is_recorded_as_the_outcome_it_says() {
    for (said, kept) in [
        (Outcome::Done, dispatchrecord::Outcome::Done),
        (Outcome::Blocked, dispatchrecord::Outcome::Blocked),
        (Outcome::Failed, dispatchrecord::Outcome::Failed),
        (Outcome::Cancelled, dispatchrecord::Outcome::Cancelled),
        (Outcome::LastMessage, dispatchrecord::Outcome::LastMessage),
    ] {
        assert_eq!(recorded_as(said, Mode::Task), kept);
    }
}

#[test]
fn a_handoff_that_says_it_was_cancelled_is_recorded_as_done() {
    assert_eq!(
        recorded_as(Outcome::Cancelled, Mode::Handoff),
        dispatchrecord::Outcome::Done
    );
}

#[test]
fn only_a_task_s_own_blocked_report_leaves_it_one_more() {
    let blocked = dispatchrecord::Outcome::Blocked;

    assert_eq!(owes_after(Mode::Task, blocked, false), Owed::Again);
    assert_eq!(owes_after(Mode::Task, blocked, true), Owed::Sent);
    assert_eq!(owes_after(Mode::Handoff, blocked, false), Owed::Sent);
    assert_eq!(
        owes_after(Mode::Task, dispatchrecord::Outcome::Failed, false),
        Owed::Sent
    );
}

#[test]
fn a_report_of_its_stop_s_says_who_stopped_it_and_any_other_says_nobody_did() {
    assert_eq!(stopped_by(false, false), (None, None));
    assert_eq!(stopped_by(false, true), (None, None));
    assert_eq!(
        stopped_by(true, false),
        (Some(EndedBy::Person), Some(EndedWay::Stopped))
    );
    assert_eq!(
        stopped_by(true, true),
        (Some(EndedBy::Limit), Some(EndedWay::Stopped))
    );
}

#[test]
fn a_task_closed_with_no_report_says_whether_the_person_or_their_limit_closed_it() {
    assert_eq!(closed_by(false), (EndedBy::Person, crate::handback::CLOSED));
    assert_eq!(
        closed_by(true),
        (EndedBy::Limit, crate::handback::CLOSED_AT_A_LIMIT)
    );
}

#[test]
fn a_program_that_ended_on_its_own_is_said_to_have_gone_with_its_runner_where_it_did() {
    assert_eq!(ended_saying(false, false), "ended without a report");
    assert_eq!(
        ended_saying(true, false),
        crate::handback::ENDED_WITH_ITS_RUNNER
    );
    assert_eq!(
        ended_saying(false, true),
        crate::handback::ENDED_LEFT_BEHIND
    );
    assert_eq!(
        ended_saying(true, true),
        crate::handback::ENDED_WITH_ITS_RUNNER
    );
}

const ITS_ID: &str = "01K6W0RKER000000000000000B";

/// The record of a task at work, asked for by a chat or, `by_person`, from its tab.
fn a_task_at_work(root: &std::path::Path, by_person: bool) -> Record {
    let chat = |chat, id: &str, name: &str| dispatchrecord::ChatRef {
        chat,
        id: Some(id.to_owned()),
        name: name.to_owned(),
        persona: None,
    };
    let opening = dispatchrecord::Opening {
        mode: dispatchrecord::Mode::Task,
        asker: dispatchrecord::Asker {
            chat: chat(3, "01K6STEWARD00000000000000A", "steward 3"),
            by_person,
            ..Default::default()
        },
        persona: None,
        worker: dispatchrecord::Worker {
            chat: chat(7, ITS_ID, "devops 7"),
            ..Default::default()
        },
        task: Some("check prod".to_owned()),
        place: Default::default(),
        brief: "Is the rollout healthy?".to_owned(),
        report_owed: true,
    };
    dispatchrecord::open(root, opening, jiff::Timestamp::UNIX_EPOCH).unwrap()
}

/// The record `id`, once its host ended it with no window there.
fn its_host_ends(root: &std::path::Path, id: &str) -> Record {
    let ended = dispatchrecord::ended_unwatched(root, ITS_ID, 7, jiff::Timestamp::UNIX_EPOCH);
    assert_eq!(ended, 1);
    dispatchrecord::read(root, id).unwrap()
}

#[test]
fn an_end_its_host_settled_is_told_once_the_report_it_owed_was_handed_over() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let task = a_task_at_work(root, false);
    assert!(!settled_by_its_host(&task), "it is at work");

    let owed = its_host_ends(root, &task.id);
    assert!(settled_by_its_host(&owed));
    assert!(!told_by_its_host(&owed), "nobody was handed it yet");

    dispatchrecord::delivered_late(root, &task.id).unwrap();
    let handed = dispatchrecord::read(root, &task.id).unwrap();
    assert!(settled_by_its_host(&handed));
    assert!(told_by_its_host(&handed));
}

#[test]
fn an_end_its_host_settled_of_the_person_s_own_task_was_told_to_nobody() {
    let project = tempfile::tempdir().unwrap();
    let task = a_task_at_work(project.path(), true);

    let ended = its_host_ends(project.path(), &task.id);

    assert!(settled_by_its_host(&ended));
    assert!(!told_by_its_host(&ended));
}

#[test]
fn a_task_that_reported_itself_was_not_settled_by_its_host() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let task = a_task_at_work(root, false);
    let ending = dispatchrecord::ended_reporting(
        &task,
        dispatchrecord::Outcome::Done,
        "all good",
        None,
        None,
    );
    dispatchrecord::close(root, &task.id, ending, jiff::Timestamp::UNIX_EPOCH).unwrap();

    let ended = dispatchrecord::read(root, &task.id).unwrap();

    assert!(!ended.running());
    assert!(!settled_by_its_host(&ended));
}

/// All a holder can know of a stopped chat.
fn known() -> StoppedChat {
    StoppedChat {
        wrote: true,
        record: Some("workspaces/alpha/sessions/1.md".to_owned()),
        below: vec!["check staging".to_owned()],
        limit: Some(Reached::Above { limit: 30 }),
        branch: Some(Branch {
            name: "check-prod".to_owned(),
            repo: "app".to_owned(),
            home: None,
        }),
    }
}

#[test]
fn a_stopped_task_s_word_says_whose_it_was_what_went_with_it_and_where_its_work_is() {
    let from = HandedFrom {
        by_person: true,
        ..from(Mode::Task, Owed::Due)
    };

    let word = stopped(&from, known());

    assert!(word.task && word.by_person);
    assert!(!word.wrote, "a task's last report was told of as it came");
    assert_eq!(word.record, known().record);
    assert_eq!(word.below, known().below);
    assert_eq!(word.limit, known().limit);
    assert_eq!(word.branch, known().branch);
}

#[test]
fn a_stopped_handoff_s_word_says_only_whether_it_wrote_and_its_record() {
    let from = HandedFrom {
        by_person: true,
        ..from(Mode::Handoff, Owed::Nothing)
    };

    assert_eq!(
        stopped(&from, known()),
        Stopped {
            wrote: true,
            record: known().record,
            ..Stopped::default()
        }
    );
}

#[test]
fn the_chat_that_asked_is_flagged_only_for_a_task_that_came_to_nothing() {
    let of = |outcome| Task {
        outcome,
        ..Task::unreported(None, false)
    };
    let reported = |outcome| Task {
        unreported: false,
        ..of(outcome)
    };

    assert_eq!(flagged(&reported(Outcome::Done)), None);
    assert_eq!(flagged(&reported(Outcome::Cancelled)), None);
    assert_eq!(flagged(&reported(Outcome::Failed)), Some(HowFailed::Failed));
    assert_eq!(
        flagged(&reported(Outcome::Blocked)),
        Some(HowFailed::Failed)
    );
    assert_eq!(
        flagged(&reported(Outcome::LastMessage)),
        Some(HowFailed::LastMessage)
    );
    assert_eq!(flagged(&of(Outcome::Failed)), Some(HowFailed::Unreported));
}

#[test]
fn a_report_goes_to_the_chat_that_asked_while_it_can_read_it_and_to_its_workspace_after() {
    let from = from(Mode::Task, Owed::Due);

    assert_eq!(goes_to(&from, true), Goes::ToTheAsker);
    assert_eq!(goes_to(&from, false), Goes::ToItsWorkspace);
}

#[test]
fn a_task_the_person_started_goes_to_no_other_chat_once_its_asker_is_gone() {
    let from = HandedFrom {
        by_person: true,
        ..from(Mode::Task, Owed::Due)
    };

    assert_eq!(goes_to(&from, true), Goes::ToTheAsker);
    assert_eq!(goes_to(&from, false), Goes::ToThePerson);
}

fn sent(task: Option<Task>, pool: Option<&str>, workspace: Option<Place>) -> Handback {
    let from = from(Mode::Task, Owed::Due);
    let sender = Sender {
        name: "reviewer `7`",
        pool,
        workspace,
    };
    written(
        &from,
        sender,
        "steward 3",
        "all good".to_owned(),
        task,
        None,
    )
}

#[test]
fn a_task_s_report_names_its_sender_as_purlis_s_own_line_can_carry_it() {
    let report = sent(Some(Task::unreported(None, false)), None, None);

    assert_eq!(
        report.from,
        crate::handback::in_purlis_s_line("reviewer `7`")
    );
    assert_eq!(report.to, "steward 3");
    assert_eq!(report.summary, "all good");
}

#[test]
fn a_handoff_s_words_name_its_sender_as_it_stands() {
    assert_eq!(sent(None, None, None).from, "reviewer `7`");
}

#[test]
fn a_report_from_a_pool_names_the_pool() {
    assert_eq!(
        sent(None, Some("fast"), None).from,
        crate::dispatchtalk::from_a_pool("reviewer `7`", "fast")
    );
}

#[test]
fn a_report_comes_from_the_workspace_its_sender_works_in_else_the_asker_s() {
    let beta = Place::Workspace("beta".to_owned());

    assert_eq!(sent(None, None, Some(beta.clone())).from_workspace, beta);
    assert_eq!(sent(None, None, None).from_workspace, Place::PlaneRoot);
    assert_eq!(sent(None, None, Some(beta)).to_workspace, Place::PlaneRoot);
}

#[test]
fn a_report_the_chat_that_asked_cancelled_for_is_no_stop_s_last_words() {
    let cancel = Stop {
        cancelling: true,
        ..ITS_LAST_TURN
    };

    assert_eq!(said(Mode::Task, Owed::Due, cancel), Ok(false));
    // A handoff sends a report only as its stop's.
    assert!(said(Mode::Handoff, Owed::Nothing, cancel).is_err());
}

#[test]
fn a_task_being_stopped_sends_what_it_owed_and_no_more() {
    let not_asked_yet = Stop {
        asked_for_it: false,
        ..ITS_LAST_TURN
    };

    assert_eq!(said(Mode::Task, Owed::Due, not_asked_yet), Ok(false));
    for owed in [Owed::Again, Owed::Waiting { request: 7 }] {
        assert!(said(Mode::Task, owed, not_asked_yet).is_err(), "{owed:?}");
    }
    assert!(said(Mode::Handoff, Owed::Nothing, not_asked_yet).is_err());
}

#[test]
fn a_task_may_still_report_while_it_owes_one_or_may_send_one_more() {
    let waiting = Owed::Waiting { request: 7 };
    let may = |stopping| {
        [
            Owed::Due,
            Owed::Again,
            waiting,
            Owed::Sent,
            Owed::Failed,
            Owed::Nothing,
        ]
        .into_iter()
        .filter(|owed| may_still_report(*owed, stopping))
        .collect::<Vec<_>>()
    };

    assert_eq!(may(false), [Owed::Due, Owed::Again, waiting]);
    assert_eq!(may(true), [Owed::Due]);
}

fn claims(outcome: Outcome) -> TaskReport {
    TaskReport {
        outcome,
        changed: None,
    }
}

#[test]
fn a_task_nobody_cancelled_cannot_say_it_was_nor_that_purlis_wrote_its_report() {
    let from = from(Mode::Task, Owed::Due);
    let known = || Known {
        cancelled: false,
        ..cancelled()
    };

    assert_eq!(
        task_part(&from, &claims(Outcome::Cancelled), known()),
        Err(crate::dispatched::NOT_CANCELLED.to_owned())
    );
    assert_eq!(
        task_part(&from, &claims(Outcome::LastMessage), known()),
        Err(crate::dispatched::NOT_LAST_MESSAGE.to_owned())
    );
    let said = task_part(&from, &claims(Outcome::Blocked), known()).unwrap();
    assert_eq!(said.outcome, Outcome::Blocked);
}

#[test]
fn a_handoff_s_report_says_no_outcome_purlis_alone_says() {
    let from = from(Mode::Handoff, Owed::Nothing);

    assert_eq!(
        taken(&from, Some(&claims(Outcome::LastMessage)), ITS_LAST_TURN),
        Err(crate::dispatched::NOT_LAST_MESSAGE.to_owned())
    );
    assert!(taken(&from, Some(&claims(Outcome::Blocked)), ITS_LAST_TURN).is_ok());
}

#[test]
fn a_task_purlis_reported_for_from_its_last_message_may_still_send_its_own() {
    let made = dispatchrecord::Outcome::LastMessage;

    let left = owes_after(Mode::Task, made, false);

    assert_eq!(left, Owed::Again);
    assert_eq!(said(Mode::Task, left, NO_STOP), Ok(false));
    assert_eq!(owes_after(Mode::Task, made, true), Owed::Sent);
}

#[test]
fn a_stop_s_word_travels_as_it_is_and_names_its_sender_as_purlis_s_own_line_can() {
    let from = from(Mode::Handoff, Owed::Nothing);
    let sender = Sender {
        name: "reviewer `7`",
        pool: None,
        workspace: None,
    };
    let word = stopped(&from, known());

    let report = written(
        &from,
        sender,
        "steward 3",
        String::new(),
        None,
        Some(word.clone()),
    );

    assert_eq!(report.stopped, Some(word));
    assert_eq!(report.task, None);
    assert_eq!(report.answered, None);
    assert_eq!(
        report.from,
        crate::handback::in_purlis_s_line("reviewer `7`")
    );
}

#[test]
fn a_dispatch_still_at_work_is_settled_by_nobody_whatever_its_record_says_ended_it() {
    let project = tempfile::tempdir().unwrap();
    let record = Record {
        ended_by: Some(EndedBy::Unreported),
        ..a_task_at_work(project.path(), false)
    };

    assert!(record.running());
    assert!(!settled_by_its_host(&record));
}
