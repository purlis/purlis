// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_core::dispatchrecord::{Asker, Changed, ChatRef, Mode, Outcome, Place, Report, Worker};

use super::*;

fn a_task(outcome: Outcome, text: &str) -> Record {
    Record {
        v: dispatchrecord::VERSION,
        id: "01K6DISPATCH00000000000000".to_owned(),
        mode: Mode::Task,
        asker: Asker {
            chat: ChatRef {
                chat: 3,
                id: Some("asker".to_owned()),
                name: "steward 3".to_owned(),
                persona: Some("steward".to_owned()),
            },
            workspace: Some("alpha".to_owned()),
            by_person: false,
            session_record: None,
            rest: Default::default(),
        },
        persona: Some("devops".to_owned()),
        worker: Worker {
            chat: ChatRef {
                chat: 7,
                id: Some("worker".to_owned()),
                name: "devops 7".to_owned(),
                persona: Some("devops".to_owned()),
            },
            harness: Some("claude".to_owned()),
            profile: Some("work".to_owned()),
            session_record: None,
            rest: Default::default(),
        },
        task: Some("check prod".to_owned()),
        place: Place {
            workspace: Some("beta".to_owned()),
            folder: Some("workspaces/beta".to_owned()),
            worktree: None,
            rest: Default::default(),
        },
        brief: "Is the rollout healthy?".to_owned(),
        report_owed: true,
        started: "2026-10-07T12:00:00+00:00".to_owned(),
        ended: Some("2026-10-07T12:04:30+00:00".to_owned()),
        report: Some(Report {
            outcome,
            text: text.to_owned(),
            changed: Changed {
                said: Some("values.yaml: replicas 2 to 3".to_owned()),
                ..Changed::default()
            },
            rest: Default::default(),
        }),
        needed_you: 0,
        messages: 0,
        talk: Vec::new(),
        last_note: None,
        usage: None,
        conversation: Some("9f2c-the-conversation".to_owned()),
        ran_on: None,
        cleared: false,
        ended_by: None,
        ended_way: None,
        kept_open: false,
        did_not_start: false,
        attempts: 0,
        worked: 0,
        limit: None,
        undelivered: None,
        settled_at_home: None,
        earlier: Vec::new(),
        waits: None,
        asker_last_record: None,
        from_a_phone: false,
        rest: Default::default(),
    }
}

#[test]
fn a_secret_in_a_finished_task_s_report_is_masked_on_its_row() {
    // #1872: a token built here from its parts, so no line of this file holds one.
    let token = format!("{}{}", "ghp_", "0123456789abcdefghijABCDEFGHIJ012345");
    let record = a_task(Outcome::Done, &format!("Signed in with {token}."));
    let drawn = row(&record, 12, Finished::of(&record).unwrap());

    assert_eq!(drawn.report, "Signed in with ***.");
}

#[test]
fn a_finished_task_s_row_says_how_it_ended_and_carries_its_report_as_written() {
    let record = a_task(Outcome::Done, "<b>Healthy</b>, 3 of 3 pods.");
    let drawn = row(&record, 12, Finished::of(&record).unwrap());

    assert_eq!(
        drawn,
        FinishedTask {
            id: "01K6DISPATCH00000000000000".to_owned(),
            // The asking chat by the number it has now, whatever it had then.
            asker: 12,
            name: "check prod".to_owned(),
            // Read from the store alone, as after a restart: no pane was left on it.
            chat: None,
            // Its chat's ULID, which the filter matches its closed row to it by (#7145).
            chat_id: Some("worker".to_owned()),
            persona: Some("devops".to_owned()),
            how: How::Done,
            outcome: "done".to_owned(),
            folds: true,
            // As written: the window draws it as text.
            report: "<b>Healthy</b>, 3 of 3 pods.".to_owned(),
            changed: Some("values.yaml: replicas 2 to 3".to_owned()),
            ended: Some("2026-10-07T12:04:30+00:00".to_owned()),
            place: "beta".to_owned(),
            branch: None,
            reopens: true,
            not_reopened: None,
            did_not_start: false,
            attempts: 0,
            waits: None,
        }
    );
}

/// **A task that ended with a gone runner has no Reopen, and its row says why** (#4420), though
/// its record names a conversation. The same words from anyone but the app change nothing.
#[test]
fn a_task_that_ended_with_a_gone_runner_is_not_reopened_and_says_why() {
    let gone = Record {
        conversation: Some("a-conversation".to_owned()),
        ended_by: Some(dispatchrecord::EndedBy::Unreported),
        ended_way: None,
        ..a_task(
            Outcome::Failed,
            purlis_core::handback::ENDED_WITH_ITS_RUNNER,
        )
    };
    let drawn = row(&gone, 3, Finished::of(&gone).unwrap());
    assert!(!drawn.reopens, "{drawn:?}");
    assert!(
        drawn
            .not_reopened
            .as_deref()
            .is_some_and(|why| why.contains("runner")),
        "{drawn:?}"
    );

    let said = Record {
        ended_by: None,
        ..gone
    };
    let drawn = row(&said, 3, Finished::of(&said).unwrap());
    assert!(drawn.reopens, "{drawn:?}");
    assert_eq!(drawn.not_reopened, None);
}

#[test]
fn a_failure_is_a_row_of_its_own_and_a_task_with_no_conversation_is_not_reopened() {
    let failed = a_task(Outcome::Failed, "The cluster refused the login.");
    let drawn = row(&failed, 3, Finished::of(&failed).unwrap());
    assert_eq!((drawn.outcome.as_str(), drawn.folds), ("failed", false));

    let unreported = Record {
        conversation: None,
        ended_by: Some(dispatchrecord::EndedBy::Unreported),
        ended_way: None,
        ..a_task(Outcome::Failed, dispatchrecord::ENDED_WITHOUT_A_REPORT)
    };
    let drawn = row(&unreported, 3, Finished::of(&unreported).unwrap());
    assert_eq!(
        (drawn.outcome.as_str(), drawn.folds, drawn.reopens),
        ("ended without a report", false, false)
    );

    let closed = a_task(Outcome::Stopped, purlis_core::handback::STOPPED);
    let drawn = row(&closed, 3, Finished::of(&closed).unwrap());
    // A record from before the way was kept: read as closed, and said to the person as
    // theirs (#1488).
    assert_eq!(
        (drawn.outcome.as_str(), drawn.how, drawn.folds),
        ("closed by you", How::ClosedByPerson, false)
    );
}

#[test]
fn a_task_that_ended_is_read_for_its_notification_as_who_asked_how_long_it_worked_and_if_it_failed()
{
    let mut record = a_task(Outcome::Failed, "cargo test failed\nmore lines");
    record.asker.by_person = true;
    record.worked = 7 * 60;
    let finish = finish_of(&record, 12).expect("a task that ended");
    assert_eq!(
        finish,
        crate::asknotify::Finish {
            id: "01K6DISPATCH00000000000000".to_owned(),
            session: 12,
            name: "check prod".to_owned(),
            failed: true,
            by_person: true,
            worked: std::time::Duration::from_secs(7 * 60),
            report: "cargo test failed\nmore lines".to_owned(),
        }
    );
}

#[test]
fn a_task_never_said_to_have_worked_is_read_as_working_from_its_start_to_its_end() {
    // Started 12:00:00, ended 12:04:30.
    let record = a_task(Outcome::Done, "done");
    let finish = finish_of(&record, 3).expect("a task that ended");
    assert_eq!(finish.worked, std::time::Duration::from_secs(270));
    assert!(!finish.failed);
    assert!(!finish.by_person);
}

#[test]
fn a_task_comes_to_nothing_when_it_failed_was_blocked_ended_unreported_or_did_not_start() {
    for (outcome, failed) in [
        (Outcome::Done, false),
        (Outcome::Cancelled, false),
        (Outcome::Blocked, true),
        (Outcome::Failed, true),
    ] {
        let record = a_task(outcome, "x");
        assert_eq!(finish_of(&record, 3).map(|one| one.failed), Some(failed));
    }
    let mut unstarted = a_task(Outcome::Failed, "x");
    unstarted.did_not_start = true;
    assert_eq!(finish_of(&unstarted, 3).map(|one| one.failed), Some(true));
    let mut stopped = a_task(Outcome::Done, "x");
    stopped.ended_by = Some(dispatchrecord::EndedBy::Person);
    assert_eq!(finish_of(&stopped, 3).map(|one| one.failed), Some(false));
    let mut unreported = a_task(Outcome::Done, "x");
    unreported.ended_by = Some(dispatchrecord::EndedBy::Unreported);
    assert_eq!(finish_of(&unreported, 3).map(|one| one.failed), Some(true));
}

#[test]
fn a_task_waiting_on_its_request_has_not_finished() {
    let dir = tempfile::tempdir().expect("a directory");
    let mut record = dispatchrecord::waiting_fixture::waiting_task_fixture(dir.path()).record;
    assert!(!is_finished(&record));
    // Whatever report its record keeps while it waits.
    record.report = a_task(Outcome::Done, "The request is open.").report;
    assert!(!is_finished(&record));
}
