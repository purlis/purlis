// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use purlis_host::Record as _;
use purlis_session_protocol::session::Exit;

use crate::dispatchrecord;
use crate::eventlog::{ArgsKey, Attributes, Began, Entry, Log, Recorder};

use super::*;

/// The device every log here is written for.
const DEVICE: &str = "01J9ZZDEVICE0000000000000";

/// An event log in `dir`, as a host opens it the first time it is needed.
fn a_log_in(dir: &Path) -> EventLog {
    let dir = dir.to_path_buf();
    EventLog::opening(move || {
        Ok(Recorder::new(
            Log::open(&dir, DEVICE)?,
            ArgsKey::open(&dir)?,
        ))
    })
}

const CHAT: &str = "01K6W0RKER000000000000000B";
const RUN: &str = "01K6W0RKRUN00000000000000B";

/// Chat `number` of the project at `root` began run [`RUN`], and a sub-agent of it ran a tool,
/// as the window tells the host's log.
fn a_chat_with_a_sub_agent(log: &EventLog, root: &Path, number: u32) {
    let record = |entry: Entry| {
        log.record(serde_json::to_value(entry).unwrap())
            .expect("the host records it");
    };
    record(Entry::Begin {
        plane: root.to_path_buf(),
        number,
        chat: CHAT.into(),
        run: RUN.into(),
        cause: Began::Start,
        attributes: Attributes::default(),
        held: false,
        trust: None,
    });
    record(Entry::Tool {
        plane: root.to_path_buf(),
        call: crate::hookwire::ToolCall {
            chat: number,
            tool_hook: "pretooluse".into(),
            tool: Some("Bash".into()),
            call: Some("toolu_01".into()),
            args: None,
            decision: crate::hookwire::Decision::None,
            rule: None,
            arm: None,
            hook_ms: 1,
            agent: Some("agent-1".into()),
            at_ms: 0,
            skill: None,
        },
    });
}

/// The sub-agents' ends in the log in `dir`: each child run's state and cause.
fn sub_agents_ended(dir: &Path) -> Vec<(String, String)> {
    crate::eventlog::read(dir)
        .expect("the log reads")
        .iter()
        .filter(|event| event.kind == "run.ended" && event.parent_run.as_deref() == Some(RUN))
        .map(|event| {
            (
                event.body["state"].as_str().unwrap_or_default().to_owned(),
                event.body["cause"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// A dispatch the chat [`CHAT`], number `number`, works, owing its report to a chat that asked.
fn a_dispatch_worked_by(root: &Path, number: u32) -> String {
    dispatchrecord::open(
        root,
        dispatchrecord::Opening {
            mode: dispatchrecord::Mode::Task,
            asker: dispatchrecord::Asker {
                chat: dispatchrecord::ChatRef {
                    chat: 99,
                    id: Some("01K6ASKER0000000000000000A".into()),
                    name: "steward 99".into(),
                    persona: Some("steward".into()),
                },
                workspace: None,
                by_person: false,
                session_record: None,
                rest: Default::default(),
            },
            persona: Some("devops".into()),
            worker: dispatchrecord::Worker {
                chat: dispatchrecord::ChatRef {
                    chat: number,
                    id: Some(CHAT.into()),
                    name: "look at the queue".into(),
                    persona: Some("devops".into()),
                },
                harness: None,
                profile: None,
                session_record: None,
                rest: Default::default(),
            },
            task: Some("look at the queue".into()),
            place: dispatchrecord::Place {
                workspace: None,
                folder: None,
                worktree: None,
                rest: Default::default(),
            },
            brief: "Look at the queue.".into(),
            report_owed: true,
        },
        jiff::Timestamp::now(),
    )
    .expect("a running dispatch")
    .id
}

fn an_end<'a>(
    root: &'a Path,
    number: u32,
    exit: Exit,
    stopped: Option<purlis_host::Stopped>,
    watched: bool,
) -> purlis_host::Ended<'a> {
    purlis_host::Ended {
        project_path: root,
        number,
        exit,
        stopped,
        watched,
    }
}

#[test]
fn a_chat_that_ends_by_itself_ends_its_sub_agents_runs_in_the_hosts_log_for_its_exit() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);

    log.ended(&an_end(project.path(), 4, Exit::Code(3), None, true));

    assert_eq!(
        sub_agents_ended(logs.path()),
        [("failed".to_owned(), "exited".to_owned())]
    );
}

#[test]
fn a_chat_the_host_stopped_ends_its_sub_agents_runs_for_that_stop() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);

    log.ended(&an_end(
        project.path(),
        4,
        Exit::Code(0),
        Some(purlis_host::Stopped::Killed),
        false,
    ));

    assert_eq!(
        sub_agents_ended(logs.path()),
        [("stopped".to_owned(), "killed".to_owned())]
    );
}

#[test]
fn a_dispatch_whose_chat_ended_with_no_window_there_ends_without_its_report() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);
    let dispatched = a_dispatch_worked_by(project.path(), 4);

    log.ended(&an_end(project.path(), 4, Exit::Code(0), None, false));

    let ended = dispatchrecord::read(project.path(), &dispatched).expect("the record");
    assert!(!ended.running());
    assert_eq!(ended.ended_by, Some(dispatchrecord::EndedBy::Unreported));
    assert_eq!(
        ended.report.map(|report| report.text),
        Some(dispatchrecord::ENDED_WITHOUT_A_REPORT.to_owned())
    );
    assert!(ended.undelivered.is_some(), "owed to the chat that asked");
}

#[test]
fn a_dispatch_whose_chat_ended_with_a_window_there_is_left_to_the_window() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);
    let watched = a_dispatch_worked_by(project.path(), 4);

    log.ended(&an_end(project.path(), 4, Exit::Code(0), None, true));

    assert!(
        dispatchrecord::read(project.path(), &watched)
            .expect("the record")
            .running(),
        "the window decides it"
    );
}

#[test]
fn a_dispatch_whose_chat_the_host_stopped_is_not_ended_as_unreported() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);
    let stopped = a_dispatch_worked_by(project.path(), 4);

    log.ended(&an_end(
        project.path(),
        4,
        Exit::Code(0),
        Some(purlis_host::Stopped::Operator),
        false,
    ));

    assert!(
        dispatchrecord::read(project.path(), &stopped)
            .expect("the record")
            .running()
    );
}

#[test]
fn a_dispatch_whose_stop_nobody_was_told_of_ends_as_one_nobody_saw() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);
    let stopped = a_dispatch_worked_by(project.path(), 4);
    let untold = Some(purlis_host::Stopped::Untold);
    let exit = || Exit::Signal("Terminated".into());

    // The window that is there says it.
    log.ended(&an_end(project.path(), 4, exit(), untold, true));
    let record = dispatchrecord::read(project.path(), &stopped).expect("the record");
    assert!(record.running());

    log.ended(&an_end(project.path(), 4, exit(), untold, false));
    let record = dispatchrecord::read(project.path(), &stopped).expect("the record");
    assert!(!record.running());
    assert!(record.undelivered.is_some(), "owed to the chat that asked");
}

#[test]
fn a_hibernated_chat_writes_no_run_ended_and_its_dispatch_is_not_ended_unreported() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);
    let dispatched = a_dispatch_worked_by(project.path(), 4);

    // No window held the project, which would end an unwatched chat's dispatch as unreported.
    log.ended(&an_end(
        project.path(),
        4,
        Exit::Signal("Terminated".into()),
        Some(purlis_host::Stopped::Hibernated),
        false,
    ));

    assert_eq!(sub_agents_ended(logs.path()), [], "no sub-agent run ends");
    assert_eq!(
        own_runs_ended(logs.path()),
        [],
        "its own run does not end either"
    );
    assert!(
        dispatchrecord::read(project.path(), &dispatched)
            .expect("the record")
            .running(),
        "a hibernation is not an end the dispatch ledger reads"
    );
    assert_eq!(
        own_runs_moved(logs.path()),
        [(
            "input-required".to_owned(),
            "hibernated".to_owned(),
            "operator".to_owned()
        )],
        "its run moves to hibernated for the operator (ADR 0076 as amended 2026-11-25)"
    );
}

#[test]
fn a_chat_its_last_host_left_running_ends_its_sub_agents_runs_as_a_crash() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);
    let left: purlis_host::Started = serde_json::from_value(serde_json::json!({
        "program": "p-4",
        "project": "01J9PRJCT00000000000000000",
        "project_path": project.path(),
        "number": 4,
    }))
    .expect("a start the last host kept");

    log.left_by_its_last_host(&left);

    assert_eq!(
        sub_agents_ended(logs.path()),
        [("failed".to_owned(), "host-crash".to_owned())]
    );
}

#[test]
fn a_write_the_host_does_not_read_is_refused_in_words() {
    let logs = tempfile::tempdir().unwrap();
    let refused = a_log_in(logs.path())
        .record(serde_json::json!({"no": "such entry"}))
        .expect_err("refused");
    assert!(refused.contains("does not read"), "{refused}");
}

#[test]
fn a_run_s_end_is_the_host_s_own_stop_first_and_then_its_exit_status() {
    use crate::session::Exit as Ended;
    use crate::state::run::{Cause, Exit, RunState, StopBy};
    assert_eq!(
        how_its_run_ended(Some(StopBy::Killed), &Ended::Code(0)),
        (RunState::Stopped, Cause::Stop(StopBy::Killed))
    );
    assert_eq!(
        how_its_run_ended(None, &Ended::Code(0)),
        (RunState::Completed, Cause::Exited(Exit::Code(0)))
    );
    assert_eq!(
        how_its_run_ended(None, &Ended::Code(3)),
        (RunState::Failed, Cause::Exited(Exit::Code(3)))
    );
    assert_eq!(
        how_its_run_ended(None, &Ended::Signal("SIGKILL".to_owned())),
        (RunState::Failed, Cause::Exited(Exit::Signal))
    );
}

/// V27b, #10269: a chat that ran on past the host that started it leaves no code to read. Its run
/// is completed where its session said first that it was over for good, and failed otherwise, with
/// the code recorded as lost either way.
#[test]
fn a_run_whose_code_is_lost_is_completed_only_after_its_session_ended() {
    use purlis_host::Record as _;
    // Said here, or by the exit alone (#10514).
    for (says_so, exit, state) in [
        (true, crate::session::NOT_KNOWN, "completed"),
        (
            false,
            crate::session::NOT_KNOWN_AFTER_ITS_SESSION,
            "completed",
        ),
        (false, crate::session::NOT_KNOWN, "failed"),
    ] {
        let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (log, root) = (a_log_in(logs.path()), project.path());
        let recorder = log.recorder().unwrap();
        recorder.lock().unwrap().knows(
            root,
            4,
            crate::eventlog::RunOf {
                chat: CHAT,
                run: RUN,
            },
        );
        if says_so {
            let report = crate::hookwire::Report {
                chat: 4,
                event: crate::state::Event::SessionEnd,
                conversation: crate::hookwire::Conversation::Unknown,
                pid: None,
                agent: None,
                detail: crate::state::Detail {
                    ending: crate::state::Ending::ForGood,
                    ..Default::default()
                },
            };
            let mut recorder = recorder.lock().unwrap();
            recorder
                .report(root, &report, crate::eventlog::Followed::No)
                .unwrap();
        }

        log.ended(&purlis_host::Ended {
            project_path: root,
            number: 4,
            exit: purlis_session_protocol::session::Exit::Signal(exit.to_owned()),
            stopped: None,
            watched: true,
        });

        let ended = crate::eventlog::read(logs.path())
            .expect("the log reads")
            .into_iter()
            .find(|event| event.kind == "run.ended")
            .expect("its run ended");
        assert_eq!(ended.body["state"], state);
        assert_eq!(ended.body["code"], "lost");
    }
}

/// #10603: a session that said it was over and went on is not over, as the chats' board has it, so a
/// crash after that is one. A compaction begins no session.
#[test]
fn a_run_that_went_on_after_its_session_ended_and_whose_code_is_lost_failed() {
    use crate::state::{Detail, Ending, Event, Started};
    use purlis_host::Record as _;
    for (then, started, state) in [
        (Event::UserPromptSubmit, Started::Unsaid, "failed"),
        (Event::SessionStart, Started::Freshly, "failed"),
        (Event::SessionStart, Started::Compacted, "completed"),
    ] {
        let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (log, root) = (a_log_in(logs.path()), project.path());
        let recorder = log.recorder().unwrap();
        {
            let mut recorder = recorder.lock().unwrap();
            let run = crate::eventlog::RunOf {
                chat: CHAT,
                run: RUN,
            };
            recorder.knows(root, 4, run);
            for event in [Event::SessionEnd, then] {
                let report = crate::hookwire::Report {
                    chat: 4,
                    event,
                    conversation: crate::hookwire::Conversation::Unknown,
                    pid: None,
                    agent: None,
                    detail: Detail {
                        ending: Ending::ForGood,
                        started,
                        ..Default::default()
                    },
                };
                recorder
                    .report(root, &report, crate::eventlog::Followed::No)
                    .unwrap();
            }
        }

        log.ended(&purlis_host::Ended {
            project_path: root,
            number: 4,
            exit: purlis_session_protocol::session::Exit::Signal(
                crate::session::NOT_KNOWN.to_owned(),
            ),
            stopped: None,
            watched: true,
        });

        let ended = crate::eventlog::read(logs.path())
            .expect("the log reads")
            .into_iter()
            .find(|event| event.kind == "run.ended")
            .expect("its run ended");
        assert_eq!(ended.body["state"], state, "{then:?}, {started:?}");
    }
}

/// A skill change a terminal asked the host to audit (SK-11a, #6030).
fn an_install_at_a_terminal() -> purlis_session_protocol::session::SkillChangeAudit {
    purlis_session_protocol::session::SkillChangeAudit {
        act: purlis_session_protocol::session::SkillAct::Install,
        level: "project".into(),
        skills: vec!["notify".into()],
        source: "https://github.com/acme/skills".into(),
        pin: "0123456789abcdef0123456789abcdef01234567".into(),
    }
}

/// A project at `dir` whose shared settings hold `table`.
fn a_project_holding(dir: &Path, table: &str) {
    std::fs::write(dir.join("charter.toml"), format!("schema = 1\n\n{table}")).unwrap();
}

#[test]
fn a_terminals_skill_change_on_an_org_project_is_one_audited_event_of_the_person_at_the_terminal() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    a_project_holding(project.path(), "[skill_policy]\nmin_age_days = 0\n");
    let log = a_log_in(logs.path());

    log.audit_skill_change(project.path(), &an_install_at_a_terminal())
        .expect("audited");

    let events = crate::eventlog::read(logs.path()).expect("the log reads");
    let audited: Vec<_> = events
        .iter()
        .filter(|event| event.kind.starts_with("skill."))
        .map(|event| (event.kind.as_str(), event.chat.clone(), event.body.clone()))
        .collect();
    assert_eq!(
        audited,
        [(
            "skill.install",
            None,
            serde_json::json!({
                "actor_kind": "human",
                "actor": "operator",
                "scope": "terminal",
                "level": "project",
                "skills": ["notify"],
                "source": "https://github.com/acme/skills",
                "pin": "0123456789abcdef0123456789abcdef01234567",
            })
        )]
    );
}

#[test]
fn a_terminals_skill_change_on_a_project_without_controls_is_refused_and_nothing_is_written() {
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    a_project_holding(project.path(), "");
    let log = a_log_in(logs.path());

    let refused = log
        .audit_skill_change(project.path(), &an_install_at_a_terminal())
        .expect_err("refused");

    assert!(refused.contains("[skill_policy]"), "{refused}");
    let events = crate::eventlog::read(logs.path()).unwrap_or_default();
    assert!(
        !events.iter().any(|event| event.kind.starts_with("skill.")),
        "nothing audited: {events:?}"
    );
}

/// The chats' own runs' ends in the log in `dir` (no parent run): each one's state and cause.
/// Each `run.moved` of a chat's own run in the log at `dir`: from, to and cause.
fn own_runs_moved(dir: &Path) -> Vec<(String, String, String)> {
    crate::eventlog::read(dir)
        .expect("the log reads")
        .iter()
        .filter(|event| event.kind == "run.moved" && event.parent_run.is_none())
        .map(|event| {
            let word = |key: &str| event.body[key].as_str().unwrap_or_default().to_owned();
            (word("from"), word("to"), word("cause"))
        })
        .collect()
}

fn own_runs_ended(dir: &Path) -> Vec<(String, String)> {
    crate::eventlog::read(dir)
        .expect("the log reads")
        .iter()
        .filter(|event| event.kind == "run.ended" && event.parent_run.is_none())
        .map(|event| {
            (
                event.body["state"].as_str().unwrap_or_default().to_owned(),
                event.body["cause"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_run_the_window_replaced_ends_superseded_in_the_hosts_log_though_the_host_closed_it() {
    // ADR 0076 §2, Q247: a run a restart for project settings replaces has ended superseded,
    // never "stopped as you closed it", where the host writes the log as where the window does.
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(logs.path());
    a_chat_with_a_sub_agent(&log, project.path(), 4);
    log.record(
        serde_json::to_value(Entry::Superseded {
            plane: project.path().to_path_buf(),
            number: 4,
        })
        .unwrap(),
    )
    .expect("the host records it");

    log.ended(&an_end(
        project.path(),
        4,
        Exit::Code(0),
        Some(purlis_host::Stopped::Closed),
        true,
    ));

    let superseded = [("completed".to_owned(), "superseded".to_owned())];
    assert_eq!(sub_agents_ended(logs.path()), superseded);
    assert_eq!(
        own_runs_ended(logs.path()),
        superseded,
        "ended once, superseded"
    );
}

/// The log as it is read back, after each event a host tells of a phone (ADR 0136 §6). That the
/// device told is the one its keys proved is the host's, in `purlis_host::phones`.
#[test]
fn every_phone_action_in_the_event_log_names_the_person_and_the_device_its_keys_proved() {
    use purlis_host::{Choice, NotPaired, NotWorkedOn, PhoneEvent, RemovedBy};
    let dir = tempfile::tempdir().unwrap();
    let log = a_log_in(dir.path());
    let device = "01J9PHNE000000000000000000";
    let outcome = purlis_session_protocol::asks::AskOutcome::Done {};
    let did = |act, choice| PhoneEvent::Did {
        device,
        action: "01J9ACTN000000000000000000",
        act,
        on: Some("01J9ASKK000000000000000000"),
        unnamed: false,
        choice: Some(choice),
        outcome: &outcome,
        unwritten: 0,
    };
    let started = PhoneEvent::Did {
        device,
        action: "01J9ACTN000000000000000001",
        act: "start_chat",
        on: None,
        unnamed: true,
        choice: None,
        outcome: &outcome,
        unwritten: 0,
    };
    for event in [
        PhoneEvent::Paired { device },
        PhoneEvent::Linked { device },
        did("answer", Choice::Allow),
        did("answer", Choice::Deny),
        did("stop", Choice::Stop),
        PhoneEvent::Refused {
            device,
            why: NotWorkedOn::Signature,
            unwritten: 3,
        },
        PhoneEvent::Removed {
            device,
            by: RemovedBy::Terminal,
        },
        PhoneEvent::Watched {
            device,
            chat: "01J9CHAT000000000000000000",
            run: "01J9RUNN000000000000000000",
        },
        PhoneEvent::Followed {
            device,
            chat: "01J9CHAT000000000000000000",
            run: "01J9RUNN000000000000000000",
        },
        PhoneEvent::NotPaired {
            why: NotPaired::WrongNumber,
            tried: 1,
        },
        started,
        PhoneEvent::KeySettled { device, used: true },
        PhoneEvent::KeyPastItsDay { device },
        PhoneEvent::KeyWaitOver { device },
    ] {
        log.phone(&event).expect("the host records it");
    }

    let read: Vec<_> = crate::eventlog::read(dir.path())
        .expect("the log reads")
        .into_iter()
        .filter(|event| event.kind.starts_with("phone."))
        .collect();

    let kinds: Vec<&str> = read.iter().map(|event| event.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "phone.paired",
            "phone.linked",
            "phone.acted",
            "phone.acted",
            "phone.acted",
            "phone.refused",
            "phone.removed",
            "phone.watched",
            "phone.followed",
            "phone.not_paired",
            "phone.acted",
            "phone.key_settled",
            "phone.key_past_its_day",
            "phone.key_wait_over",
        ]
    );
    for event in &read {
        // Nobody's device yet, where no phone was paired.
        let whose = (event.kind != "phone.not_paired").then_some(device);
        assert_eq!(event.body["device"].as_str(), whose, "{}", event.kind);
        if whose.is_some() {
            // What ran out by the clock is nobody's act.
            let by = match event.kind.as_str() {
                "phone.key_past_its_day" | "phone.key_wait_over" => "purlis",
                _ => "person",
            };
            assert_eq!(event.body["by"], by, "{}", event.kind);
        }
    }
    let said = |at: usize, what: &str| read[at].body[what].as_str().unwrap_or_default().to_owned();
    assert_eq!(
        [said(2, "choice"), said(3, "choice"), said(4, "choice")],
        ["allow", "deny", "stop"]
    );
    assert_eq!(said(5, "why"), "signature");
    assert_eq!(read[5].body["unwritten"], 3);
    assert_eq!(said(6, "removed_by"), "terminal");
    assert_eq!(said(7, "on"), "01J9CHAT000000000000000000");
    assert_eq!(said(7, "run"), "01J9RUNN000000000000000000");
    assert_eq!(said(8, "on"), "01J9CHAT000000000000000000");
    assert_eq!(said(8, "run"), "01J9RUNN000000000000000000");
    assert_eq!(said(9, "why"), "wrong_number");
    // A chat the host cannot name is said to be one, and no id is made up for it.
    assert_eq!(read[10].body["unnamed"], true);
    assert_eq!(read[10].body["on"], serde_json::Value::Null);
    assert_eq!(read[2].body["unnamed"], false);
    assert_eq!(read[11].body["used"], true);
}
