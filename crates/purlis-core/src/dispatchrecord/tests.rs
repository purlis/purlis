// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

mod above;
mod lineage;

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn at(time: &str) -> jiff::Timestamp {
    str::parse::<jiff::Timestamp>(time).unwrap()
}

fn steward() -> ChatRef {
    ChatRef {
        chat: 3,
        id: Some("01K6ASKER0000000000000000A".to_owned()),
        name: "steward 3".to_owned(),
        persona: Some("steward".to_owned()),
    }
}

fn devops() -> ChatRef {
    ChatRef {
        chat: 7,
        id: Some("01K6W0RKER000000000000000B".to_owned()),
        name: "check prod".to_owned(),
        persona: Some("devops".to_owned()),
    }
}

/// A handoff from `steward 3` in `alpha` to `devops`, asking for a report.
fn a_handoff() -> Opening {
    Opening {
        mode: Mode::Handoff,
        asker: Asker {
            chat: steward(),
            workspace: Some("alpha".to_owned()),
            by_person: false,
            session_record: None,
            rest: Default::default(),
        },
        persona: Some("devops".to_owned()),
        worker: Worker {
            chat: devops(),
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
        brief: "# Check prod\nIs the rollout healthy?".to_owned(),
        report_owed: true,
    }
}

fn done(text: &str) -> Report {
    Report {
        outcome: Outcome::Done,
        text: text.to_owned(),
        changed: Changed {
            said: Some("values.yaml: replicas 2 to 3\nbranch fix/rollout, 1 commit".to_owned()),
            files: vec!["deploy/values.yaml".to_owned()],
            commits: vec!["3a823aab".to_owned()],
            branch: Some("fix/rollout".to_owned()),
            rest: Default::default(),
        },
        rest: Default::default(),
    }
}

#[test]
fn a_cancelled_task_is_recorded_as_cancelled_and_not_as_failed() {
    // D-1441-15, D-T59-j5: the record has a word of its own for a task its asking chat
    // cancelled, written as `cancelled` and read back so.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let cancelled = Report {
        outcome: Outcome::Cancelled,
        text: "Stopped half way: two of five hosts checked.".to_owned(),
        changed: Changed::default(),
        rest: Default::default(),
    };
    close(
        &root,
        &opened.id,
        Ending {
            report: Some(cancelled.clone()),
            usage: None,
        },
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();

    let record = read(&root, &opened.id).expect("it reads");
    assert_eq!(record.report, Some(cancelled));
    assert_eq!(Outcome::Cancelled.word(), "cancelled");
    // And one for a chat the person stopped (D-T59-j10), which did not fail by itself.
    assert_eq!(Outcome::Stopped.word(), "stopped");
    assert_eq!(
        serde_json::to_string(&Outcome::Stopped).unwrap(),
        r#""stopped""#
    );
    let text = std::fs::read_to_string(
        std::fs::read_dir(dir(&root))
            .unwrap()
            .flatten()
            .next()
            .expect("one record")
            .path(),
    )
    .unwrap();
    assert!(text.contains(r#""outcome": "cancelled""#), "{text}");
}

#[test]
fn a_finished_dispatch_s_record_holds_every_field() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    note(&root, &opened.id, Event::NeededYou).unwrap();
    note(&root, &opened.id, Event::NeededYou).unwrap();
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "Two of three pods ready.",
        at("2026-10-07T12:02:00Z"),
    )
    .unwrap();

    let closed = close(
        &root,
        &opened.id,
        Ending {
            report: Some(done("Healthy: 3 of 3 pods ready.")),
            usage: Some(Usage {
                input_tokens: Some(15_234),
                output_tokens: Some(4_521),
                cost_usd: Some(0.42),
            }),
        },
        at("2026-10-07T12:04:30Z"),
    )
    .unwrap();

    assert!(closed);
    // Read back from the disk, as the app reads it after a restart.
    let records = list(&root);
    assert_eq!(records.len(), 1, "{records:?}");
    let record = &records[0];
    assert_eq!(record.id, opened.id);
    // Who asked: the chat and its persona.
    assert_eq!(record.asker.chat, steward());
    assert_eq!(record.asker.workspace.as_deref(), Some("alpha"));
    assert!(!record.asker.by_person);
    // Which persona it went to, and the chat that ran as it.
    assert_eq!(record.persona.as_deref(), Some("devops"));
    assert_eq!(record.worker.chat, devops());
    assert_eq!(record.worker.harness.as_deref(), Some("claude"));
    assert_eq!(record.mode, Mode::Handoff);
    // Where it worked.
    assert_eq!(record.place.workspace.as_deref(), Some("beta"));
    assert_eq!(record.place.folder.as_deref(), Some("workspaces/beta"));
    assert_eq!(record.task.as_deref(), Some("check prod"));
    assert_eq!(record.brief, "# Check prod\nIs the rollout healthy?");
    // The report: outcome, text, what changed.
    assert_eq!(record.report, Some(done("Healthy: 3 of 3 pods ready.")));
    assert_eq!(record.started, "2026-10-07T12:00:00+00:00");
    assert_eq!(record.ended.as_deref(), Some("2026-10-07T12:04:30+00:00"));
    assert_eq!(record.needed_you, 2);
    assert_eq!(record.messages, 1);
    assert_eq!(
        record.usage,
        Some(Usage {
            input_tokens: Some(15_234),
            output_tokens: Some(4_521),
            cost_usd: Some(0.42),
        })
    );
}

#[test]
fn cost_is_absent_and_not_zero_for_a_harness_that_reports_none() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    // A harness that says nothing, and one whose figure is empty: neither is a zero.
    close(
        &root,
        &opened.id,
        Ending {
            report: Some(done("ok")),
            usage: Some(Usage::default()),
        },
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();

    let record = read(&root, &opened.id).expect("the record");
    assert_eq!(record.usage, None);
    let text = std::fs::read_to_string(dir(&root).join(format!("{}.json", opened.id))).unwrap();
    assert!(!text.contains("usage"), "{text}");
    assert!(!text.contains("cost"), "{text}");
    assert!(!text.contains("tokens"), "{text}");
}

#[test]
fn a_harness_that_reports_only_tokens_has_no_cost() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    close(
        &root,
        &opened.id,
        Ending {
            report: None,
            usage: Some(Usage {
                input_tokens: Some(10),
                output_tokens: None,
                cost_usd: None,
            }),
        },
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();

    let usage = read(&root, &opened.id).unwrap().usage.expect("its tokens");
    assert_eq!(usage.input_tokens, Some(10));
    assert_eq!(usage.cost_usd, None);
}

#[test]
fn what_a_chat_said_it_cost_after_its_report_is_kept_once_it_has_gone() {
    // #1457: the figure at the report was read while the reporting turn still ran.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let said = |input| Usage {
        input_tokens: Some(input),
        ..Usage::default()
    };
    // Nothing is kept over a record still running: its end keeps its figure.
    assert!(!usage_settled(&root, &opened.id, said(5)).unwrap());
    assert_eq!(read(&root, &opened.id).unwrap().usage, None);
    let ending = Ending {
        report: Some(done("ok")),
        usage: Some(said(10)),
    };
    assert!(close(&root, &opened.id, ending, at("2026-10-07T12:01:00Z")).unwrap());

    assert!(usage_settled(&root, &opened.id, said(12)).unwrap());
    assert!(
        !usage_settled(&root, &opened.id, said(12)).unwrap(),
        "unchanged"
    );
    assert!(!usage_settled(&root, &opened.id, Usage::default()).unwrap());
    // A lower figure is another run of the chat counting from nothing, not more of this one.
    assert!(!usage_settled(&root, &opened.id, said(3)).unwrap(), "lower");
    assert!(
        !usage_settled(
            &root,
            &opened.id,
            Usage {
                cost_usd: Some(1.0),
                ..Usage::default()
            }
        )
        .unwrap(),
        "silent on the tokens it had"
    );
    let record = read(&root, &opened.id).unwrap();
    assert_eq!(record.usage, Some(said(12)));
    assert_eq!(record.report, Some(done("ok")), "nothing else of it moves");
}

#[test]
fn the_files_a_task_changed_are_written_beside_its_report_and_only_there() {
    // #1457: the app reads them from the task's folder once it reported.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let files = ["src/app.rs".to_owned(), "docs/guide.md".to_owned()];
    // A record still running has no report to list them beside.
    assert!(!changed_files(&root, &opened.id, &files).unwrap());
    let ending = Ending {
        report: Some(Report {
            outcome: Outcome::Done,
            text: "Done.".to_owned(),
            changed: Changed {
                said: Some("the fix".to_owned()),
                ..Changed::default()
            },
            rest: Default::default(),
        }),
        usage: None,
    };
    assert!(close(&root, &opened.id, ending, at("2026-10-07T12:01:00Z")).unwrap());

    assert!(changed_files(&root, &opened.id, &files).unwrap());
    // The same list again writes nothing.
    assert!(!changed_files(&root, &opened.id, &files).unwrap());
    assert!(!changed_files(&root, "01K6NOSUCHRECORD0000000000", &files).unwrap());

    let record = read(&root, &opened.id).unwrap();
    let changed = record.report.clone().unwrap().changed;
    assert_eq!(changed.files, files);
    assert_eq!(
        changed.said.as_deref(),
        Some("the fix"),
        "its words are kept"
    );
    assert!(sound(&record));

    // Held to the most a record lists, as the store writes every list.
    let many: Vec<String> = (0..MOST_LISTED + 5)
        .map(|n| format!("src/f{n}.rs"))
        .collect();
    assert!(changed_files(&root, &opened.id, &many).unwrap());
    let record = read(&root, &opened.id).unwrap();
    assert_eq!(
        record.report.clone().unwrap().changed.files.len(),
        MOST_LISTED
    );
    assert!(sound(&record));
}

#[test]
fn a_dispatch_ends_once_and_its_first_ending_is_kept() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let first = Ending {
        report: Some(done("first")),
        usage: None,
    };
    assert!(close(&root, &opened.id, first, at("2026-10-07T12:01:00Z")).unwrap());

    let again = Ending {
        report: Some(Report {
            outcome: Outcome::Failed,
            text: "second".to_owned(),
            changed: Changed::default(),
            rest: Default::default(),
        }),
        usage: Some(Usage {
            cost_usd: Some(9.0),
            ..Usage::default()
        }),
    };
    assert!(!close(&root, &opened.id, again, at("2026-10-07T13:00:00Z")).unwrap());
    // And it counts nothing more.
    assert!(!note(&root, &opened.id, Event::NeededYou).unwrap());

    let record = read(&root, &opened.id).unwrap();
    assert_eq!(record.report, Some(done("first")));
    assert_eq!(record.ended.as_deref(), Some("2026-10-07T12:01:00+00:00"));
    assert_eq!(record.usage, None);
    assert_eq!(record.needed_you, 0);
}

#[test]
fn a_task_s_later_report_ends_its_record_and_keeps_the_one_before() {
    // #1768: a blocked task, or one the person took up again, reports once more. The record
    // ends with that report, and the earlier one stays, with when it was sent.
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let blocked = Report {
        outcome: Outcome::Blocked,
        text: "Waiting on the VPN.".to_owned(),
        changed: Changed::default(),
        rest: Default::default(),
    };
    let first = Ending {
        report: Some(blocked.clone()),
        usage: None,
    };
    assert!(close(&root, &opened.id, first, at("2026-10-07T12:01:00Z")).unwrap());

    let later = Ending {
        report: Some(done("Drill passed.")),
        usage: None,
    };
    assert!(reported_again(&root, &opened.id, later, at("2026-10-07T12:30:00Z")).unwrap());

    let record = read(&root, &opened.id).unwrap();
    assert_eq!(record.report, Some(done("Drill passed.")));
    assert_eq!(record.ended.as_deref(), Some("2026-10-07T12:30:00+00:00"));
    assert_eq!(
        record.earlier,
        [Earlier {
            at: "2026-10-07T12:01:00+00:00".to_owned(),
            report: blocked,
            rest: Default::default(),
        }]
    );
    assert!(sound(&record));
    // The timeline has both, the later one last.
    let lines = crate::activity::lines_of(&record, 1);
    assert_eq!(
        lines
            .iter()
            .filter_map(|line| line.outcome)
            .collect::<Vec<_>>(),
        [Outcome::Blocked, Outcome::Done]
    );
}

#[test]
fn a_record_still_running_or_never_a_task_s_is_not_reported_again() {
    let (_d, root) = project();
    let running = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let later = || Ending {
        report: Some(done("more")),
        usage: None,
    };
    assert!(!reported_again(&root, &running.id, later(), at("2026-10-07T12:30:00Z")).unwrap());
    assert!(read(&root, &running.id).unwrap().running());

    let handoff = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let first = Ending {
        report: Some(done("first")),
        usage: None,
    };
    assert!(close(&root, &handoff.id, first, at("2026-10-07T12:01:00Z")).unwrap());
    assert!(!reported_again(&root, &handoff.id, later(), at("2026-10-07T12:30:00Z")).unwrap());
    assert_eq!(
        read(&root, &handoff.id).unwrap().report,
        Some(done("first"))
    );
}

/// **A task purlis or the person ended is never reported again** (#1768): its report is the
/// app's word on how it ended, and a later report of the chat's does not take its place under
/// that word.
#[test]
fn a_task_purlis_or_the_person_ended_is_not_reported_again() {
    let (_d, root) = project();
    for by in [EndedBy::Unreported, EndedBy::Person, EndedBy::Limit] {
        let task = open(
            &root,
            Opening {
                mode: Mode::Task,
                ..a_handoff()
            },
            at("2026-10-07T12:00:00Z"),
        )
        .unwrap();
        let ended = Ending {
            report: Some(Report {
                outcome: Outcome::Failed,
                text: crate::handback::UNREPORTED.to_owned(),
                changed: Changed::default(),
                rest: Default::default(),
            }),
            usage: None,
        };
        assert!(close_by(&root, &task.id, ended, Some(by), at("2026-10-07T12:01:00Z")).unwrap());
        let later = Ending {
            report: Some(done("more")),
            usage: None,
        };

        assert!(
            !reported_again(&root, &task.id, later, at("2026-10-07T12:30:00Z")).unwrap(),
            "{by:?}"
        );

        let record = read(&root, &task.id).unwrap();
        assert_eq!(record.ended_by, Some(by));
        assert_eq!(
            record.report.map(|report| report.text),
            Some(crate::handback::UNREPORTED.to_owned()),
            "{by:?}"
        );
        assert!(record.earlier.is_empty(), "{by:?}");
    }
}

#[test]
fn a_running_dispatch_has_no_end_and_no_report() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    let record = read(&root, &opened.id).unwrap();

    assert!(record.running());
    assert_eq!(record.ended, None);
    assert_eq!(record.report, None);
    assert_eq!(
        running_for(&root, &devops()).map(|found| found.id),
        Some(opened.id)
    );
    assert_eq!(running_for(&root, &steward()), None);
}

#[test]
fn records_are_listed_newest_first() {
    let (_d, root) = project();
    let first = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    let second = open(&root, a_handoff(), at("2026-10-07T12:00:01Z")).unwrap();

    let ids: Vec<String> = list(&root).into_iter().map(|record| record.id).collect();

    assert_eq!(ids, vec![second.id, first.id]);
}

#[test]
fn a_name_that_is_not_a_record_s_id_reads_and_writes_nothing() {
    let (_d, root) = project();
    open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let outside = root.join("outside.json");
    std::fs::write(&outside, "{}").unwrap();

    for id in ["../../outside", "", ".", "..", "x/y", "not-a-ulid"] {
        assert_eq!(read(&root, id), None, "{id}");
        assert!(!note(&root, id, Event::NeededYou).unwrap(), "{id}");
        assert!(
            !close(&root, id, Ending::default(), at("2026-10-07T12:01:00Z")).unwrap(),
            "{id}"
        );
    }
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "{}");
}

#[test]
fn a_file_that_is_not_a_record_of_this_version_is_skipped_and_left_as_it_is() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let newer = dir(&root).join("01K6NEWER00000000000000000.json");
    let said = "{\"v\": 2, \"id\": \"01K6NEWER00000000000000000\"}\n";
    std::fs::write(&newer, said).unwrap();
    std::fs::write(dir(&root).join("notes.txt"), "mine").unwrap();

    let ids: Vec<String> = list(&root).into_iter().map(|record| record.id).collect();

    assert_eq!(ids, vec![opened.id]);
    assert_eq!(std::fs::read_to_string(&newer).unwrap(), said);
}

#[cfg(unix)]
#[test]
fn a_record_is_private_to_the_person() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    let mode = std::fs::metadata(dir(&root).join(format!("{}.json", opened.id)))
        .unwrap()
        .permissions()
        .mode();

    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_record_lives_in_the_app_s_state_and_nowhere_git_carries() {
    let (_d, root) = project();
    open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    assert_eq!(
        dir(&root),
        crate::names::state(&root).join("app").join("dispatches")
    );
    // Nothing in the committed dispatch log.
    assert!(!crate::dispatch::dir(&root).exists());
}

#[test]
fn a_chat_that_went_without_reporting_is_settled_as_failed_where_it_owed_a_report() {
    let (_d, root) = project();
    let owed = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let not_owed = open(
        &root,
        Opening {
            report_owed: false,
            worker: Worker {
                chat: ChatRef {
                    chat: 8,
                    id: None,
                    name: "devops 8".to_owned(),
                    persona: Some("devops".to_owned()),
                },
                ..a_handoff().worker
            },
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let still_running = open(
        &root,
        Opening {
            worker: Worker {
                chat: ChatRef {
                    chat: 9,
                    id: None,
                    name: "devops 9".to_owned(),
                    persona: Some("devops".to_owned()),
                },
                ..a_handoff().worker
            },
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    let ended = settle(&root, |chat| chat.chat == 9, at("2026-10-08T09:00:00Z"));

    assert_eq!(ended, 2);
    let owed = read(&root, &owed.id).unwrap();
    assert_eq!(
        owed.report,
        Some(Report {
            outcome: Outcome::Failed,
            text: "ended without a report".to_owned(),
            changed: Changed::default(),
            rest: Default::default(),
        })
    );
    assert_eq!(owed.ended.as_deref(), Some("2026-10-08T09:00:00+00:00"));
    let not_owed = read(&root, &not_owed.id).unwrap();
    assert!(!not_owed.running());
    assert_eq!(not_owed.report, None);
    assert!(read(&root, &still_running.id).unwrap().running());
}

#[test]
fn opening_a_project_with_no_reopen_record_settles_every_running_dispatch() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 1);

    assert!(!read(&root, &opened.id).unwrap().running());
}

#[test]
fn a_reopen_record_that_cannot_be_read_settles_nothing() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let reopen = crate::reopen::path(&root);
    std::fs::create_dir_all(reopen.parent().unwrap()).unwrap();
    std::fs::write(&reopen, "{ not json").unwrap();

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 0);

    assert!(read(&root, &opened.id).unwrap().running());
}

/// #10618: the project's home started the dispatch's chat, and no reopen record names it.
#[test]
fn a_dispatch_of_a_chat_the_projects_home_started_is_not_settled_as_the_project_opens() {
    let its = |chat: &ChatRef| {
        let id = chat.id.as_deref().expect("it has an id");
        let number = chat.chat;
        format!(r#"{{"v":1,"chats":[{{"id":"{id}","number":{number}}}]}}"#)
    };
    let another = r#"{"v":1,"chats":[{"id":"01K6AN0THER000000000000000","number":70}]}"#;
    for (home, settled) in [
        (its(&devops()), 0),
        (another.to_owned(), 1),
        ("not json".to_owned(), 0),
    ] {
        let (_d, root) = project();
        let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
        let file = crate::homechats::path(&root);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &home).unwrap();

        assert_eq!(
            settle_on_open(&root, at("2026-10-08T09:00:00Z")),
            settled,
            "{home}"
        );

        assert_eq!(
            read(&root, &opened.id).unwrap().running(),
            settled == 0,
            "{home}"
        );
    }
}

#[test]
fn a_session_record_lists_the_dispatches_its_chat_asked_for() {
    let (_d, root) = project();
    let first = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    let second = open(&root, a_handoff(), at("2026-10-07T12:10:00Z")).unwrap();
    let path = "workspaces/alpha/sessions/20261007-130000-rollout.md";

    assert_eq!(session_recorded(&root, &steward(), path), 2);
    // A dispatch it makes afterwards belongs to its next record.
    std::thread::sleep(std::time::Duration::from_millis(3));
    let later = open(&root, a_handoff(), at("2026-10-07T14:00:00Z")).unwrap();
    let next = "workspaces/alpha/sessions/20261007-150000-again.md";
    // Listed on it, and every dispatch the chat asked for knows it as its newest (#1513),
    // which is kept once for the chat and not written into each (#8558): only the one listed
    // on it changes.
    assert_eq!(session_recorded(&root, &steward(), next), 1);
    for one in [&first, &second, &later] {
        assert_eq!(
            asker_last_record(&root, &read(&root, &one.id).unwrap()).as_deref(),
            Some(next)
        );
    }
    assert_eq!(
        askers::wrote(&root, next).as_deref(),
        steward().id.as_deref(),
        "a Resume from it finds the chat that wrote it"
    );
    assert_eq!(askers::wrote(&root, path), None, "no longer its newest");

    let ids = |path: &str| -> Vec<String> {
        listed_on(&root, path)
            .into_iter()
            .map(|record| record.id)
            .collect()
    };
    // In the order they were made.
    assert_eq!(ids(path), vec![first.id, second.id]);
    assert_eq!(ids(next), vec![later.id]);
    assert_eq!(
        ids("workspaces/alpha/sessions/another.md"),
        Vec::<String>::new()
    );
}

/// A dispatch id minted `ago` before `now`, as [`mint`] would have minted it then.
fn minted_before(now: jiff::Timestamp, ago: jiff::SignedDuration) -> String {
    let ms = u64::try_from((now - ago).as_millisecond()).unwrap();
    ulid::Ulid::from_parts(ms, distinct_bits()).to_string()
}

fn distinct_bits() -> u128 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    u128::from(NEXT.fetch_add(1, Ordering::Relaxed))
}

#[test]
fn a_session_record_reads_and_writes_only_the_records_it_changes_8558() {
    // #8558: a steward that had asked for hundreds of tasks wrote its session record, and the
    // answer read every record in the store and rewrote each it had asked for, under the
    // store's lock, until its asker gave up waiting ("os error 35").
    let (_d, root) = project();
    let now = jiff::Timestamp::now();
    let hour = jiff::SignedDuration::from_hours(1);
    let task = || Opening {
        mode: Mode::Task,
        ..a_handoff()
    };
    const ENDED: usize = 40;
    for _ in 0..ENDED {
        let id = minted_before(now, hour * 2);
        open_as(&root, id.clone(), task(), at("2026-10-07T12:00:00Z")).unwrap();
        close(&root, &id, Ending::default(), at("2026-10-07T12:30:00Z")).unwrap();
    }
    let first = "workspaces/alpha/sessions/first.md";
    session_recorded_at(&root, &steward(), first, now - hour);
    let running = minted_before(now, jiff::SignedDuration::from_mins(1));
    open_as(&root, running.clone(), task(), at("2026-10-07T13:00:00Z")).unwrap();
    let _ = reads::taken();
    let wrote = writes_to(&root);

    let second = "workspaces/alpha/sessions/second.md";
    assert_eq!(session_recorded_at(&root, &steward(), second, now), 1);

    let reads = reads::taken();
    let writes = writes_to(&root) - wrote;
    assert!(
        reads <= 2,
        "{reads} records read for one session record, of {ENDED} ended and one running"
    );
    assert_eq!(
        writes, 1,
        "{writes} records written: only the dispatch listed on it changes"
    );
    let record = read(&root, &running).unwrap();
    assert_eq!(record.asker.session_record.as_deref(), Some(second));
    assert_eq!(asker_last_record(&root, &record).as_deref(), Some(second));
}

#[test]
fn a_dispatch_whose_record_could_not_be_written_is_listed_on_the_next_session_record_9641() {
    // #9641: the chat's file moved past a dispatch whose write failed, so no later session
    // record looked at it again once it had ended.
    let (_d, root) = project();
    let now = jiff::Timestamp::now();
    let hour = jiff::SignedDuration::from_hours(1);
    let asked = minted_before(now, hour * 2);
    open_as(
        &root,
        asked.clone(),
        a_handoff(),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    close(&root, &asked, Ending::default(), at("2026-10-07T12:30:00Z")).unwrap();
    let first = "workspaces/alpha/sessions/20261007-130000-first.md";

    failing_writes::set(true);
    let changed = session_recorded_at(&root, &steward(), first, now - hour);
    failing_writes::set(false);
    assert_eq!(changed, 0, "its write failed");
    assert_eq!(read(&root, &asked).unwrap().asker.session_record, None);

    let second = "workspaces/alpha/sessions/20261007-150000-second.md";
    assert_eq!(session_recorded_at(&root, &steward(), second, now), 1);
    assert_eq!(
        read(&root, &asked).unwrap().asker.session_record.as_deref(),
        Some(second),
        "the dispatch is listed on the record after the one whose write failed"
    );
}

/// A worktree task's record as it is opened before its cut ([`before_its_start`]): its chat
/// has a number and no id yet.
fn opened_before_the_cut() -> Opening {
    Opening {
        mode: Mode::Task,
        worker: Worker {
            chat: ChatRef {
                chat: 12,
                id: None,
                name: "the fix".to_owned(),
                persona: Some("devops".to_owned()),
            },
            harness: None,
            profile: Some("work".to_owned()),
            session_record: None,
            rest: Default::default(),
        },
        place: Place {
            worktree: Some(Worktree {
                repo: "purlis".to_owned(),
                piece: "the-fix".to_owned(),
                branch: Some("the-fix".to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            }),
            ..a_handoff().place
        },
        ..a_handoff()
    }
}

#[test]
fn a_record_written_over_at_its_chat_s_start_keeps_the_session_record_that_lists_it_9641() {
    // #9641: the record opened before a worktree task's cut is written over when its chat
    // starts (or fails to). Its asking chat may write a session record in between, which lists
    // it; the write-over dropped that, and the chat's file had moved past the dispatch, so no
    // later record listed it either.
    let (_d, root) = project();
    let id = mint();
    open_as(
        &root,
        id.clone(),
        opened_before_the_cut(),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    assert!(before_its_start(&read(&root, &id).unwrap()));
    let path = "workspaces/alpha/sessions/20261007-120100-rollout.md";
    assert_eq!(session_recorded(&root, &steward(), path), 1);

    let started = Opening {
        worker: Worker {
            chat: ChatRef {
                id: Some("01K6W0RKER000000000000000C".to_owned()),
                ..opened_before_the_cut().worker.chat
            },
            harness: Some("claude".to_owned()),
            ..opened_before_the_cut().worker
        },
        ..opened_before_the_cut()
    };
    open_as(&root, id.clone(), started, at("2026-10-07T12:02:00Z")).unwrap();

    let record = read(&root, &id).unwrap();
    assert_eq!(
        record.worker.harness.as_deref(),
        Some("claude"),
        "written over"
    );
    assert_eq!(
        record.asker.session_record.as_deref(),
        Some(path),
        "still listed on the record its chat wrote before the start"
    );
    assert_eq!(asker_last_record(&root, &record).as_deref(), Some(path));
}

#[test]
fn a_record_an_older_build_named_a_newer_session_record_on_is_read_as_newer_9641() {
    // #9641: after a downgrade, a build from before #8558 keeps a chat's newest record on each
    // dispatch it asked for and never writes the chat's file. Back on this build, the file
    // was preferred, though it named an older record.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let older = "workspaces/alpha/sessions/20261007-130000-before-the-downgrade.md";
    session_recorded(&root, &steward(), older);
    let newer = "workspaces/alpha/sessions/20261008-090000-on-the-older-build.md";
    change(&root, &opened.id, |record| {
        record.asker_last_record = Some(newer.to_owned());
        true
    })
    .unwrap();

    let record = read(&root, &opened.id).unwrap();
    assert_eq!(asker_last_record(&root, &record).as_deref(), Some(newer));

    // And the file where it is the newer.
    let newest = "workspaces/alpha/sessions/20261009-090000-back-on-this-build.md";
    session_recorded(&root, &steward(), newest);
    let record = read(&root, &opened.id).unwrap();
    assert_eq!(asker_last_record(&root, &record).as_deref(), Some(newest));
}

#[test]
fn a_session_record_reads_and_writes_only_the_dispatches_its_chat_worked_that_it_changes_9641() {
    // #9641, as #8558 for the asker: every session record a persona chat wrote rewrote every
    // dispatch it had ever worked, to name it as the newest.
    let (_d, root) = project();
    let now = jiff::Timestamp::now();
    let hour = jiff::SignedDuration::from_hours(1);
    const WORKED: usize = 30;
    let mut worked = Vec::new();
    for _ in 0..WORKED {
        let id = minted_before(now, hour * 2);
        open_as(&root, id.clone(), a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
        close(&root, &id, Ending::default(), at("2026-10-07T12:30:00Z")).unwrap();
        worked.push(id);
    }
    let first = "workspaces/beta/sessions/20261007-130000-first.md";
    assert_eq!(
        session_recorded_at(&root, &devops(), first, now - hour),
        WORKED
    );
    let _ = reads::taken();
    let wrote = writes_to(&root);

    let second = "workspaces/beta/sessions/20261007-150000-second.md";
    session_recorded_at(&root, &devops(), second, now);

    let reads = reads::taken();
    let writes = writes_to(&root) - wrote;
    assert!(
        reads <= 2,
        "{reads} records read for one session record of a chat that worked {WORKED}"
    );
    assert_eq!(writes, 0, "{writes} records written: none of them changes");
    for id in &worked {
        let record = read(&root, id).unwrap();
        assert_eq!(record.worker.session_record.as_deref(), Some(first));
        assert_eq!(worker_last_record(&root, &record).as_deref(), Some(second));
    }
}

/// A task `devops` worked and reported on, then the two session records it wrote after it, an
/// hour apart, as #9641 keeps them: the record's key names the first, the chat's file its newest.
fn a_task_reported_then_two_session_records(root: &Path) -> (Record, &'static str) {
    let now = jiff::Timestamp::now();
    let hour = jiff::SignedDuration::from_hours(1);
    let id = minted_before(now, hour * 2);
    let task = Opening {
        mode: Mode::Task,
        ..a_handoff()
    };
    open_as(root, id.clone(), task, at("2026-10-07T12:00:00Z")).unwrap();
    let ending = Ending {
        report: Some(done("healthy")),
        usage: None,
    };
    close(root, &id, ending, at("2026-10-07T12:30:00Z")).unwrap();
    let first = "workspaces/beta/sessions/20261007-130000-first.md";
    let second = "workspaces/beta/sessions/20261007-150000-second.md";
    session_recorded_at(root, &devops(), first, now - hour);
    session_recorded_at(root, &devops(), second, now);
    let record = read(root, &id).unwrap();
    assert_eq!(record.worker.session_record.as_deref(), Some(first));
    (record, second)
}

#[test]
fn a_restored_report_names_the_persona_chat_s_second_session_record_not_its_first() {
    // #9641's review: the record's key names the chat's first since #9641, and a report rebuilt
    // from the record (after a relaunch, or taken back) read it as the chat's newest.
    let (_d, root) = project();
    let (record, second) = a_task_reported_then_two_session_records(&root);

    let told = crate::dispatchrestart::report_of(&root, &record).expect("its report");

    assert_eq!(
        told.task.and_then(|task| task.record).as_deref(),
        Some(second)
    );
}

#[test]
fn the_chats_feed_names_an_ended_persona_chat_s_second_session_record_not_its_first() {
    // #9641's review: the `purlis.chats` feed's ended worker chats read the record's key.
    let (_d, root) = project();
    a_task_reported_then_two_session_records(&root);
    let asked = crate::catalogue::chats::Asked {
        history: true,
        limit: crate::catalogue::chats::HISTORY_DEFAULT,
    };

    let data = crate::catalogue::chats::answer(&root, &[], &list(&root), "beta", asked);

    let named: Vec<&str> = data["chats"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|chat| chat["session_record"].as_str())
        .collect();
    assert_eq!(named, ["20261007-150000-second.md"]);
}

#[test]
fn the_persona_chat_s_own_session_record_is_named_on_its_dispatch() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    close(
        &root,
        &opened.id,
        Ending::default(),
        at("2026-10-07T12:30:00Z"),
    )
    .unwrap();
    let path = "workspaces/beta/sessions/20261007-123000-check-prod.md";

    // After the dispatch ended: a record is written as its chat closes.
    assert_eq!(session_recorded(&root, &devops(), path), 1);

    let record = read(&root, &opened.id).unwrap();
    assert_eq!(record.worker.session_record.as_deref(), Some(path));
    assert_eq!(record.asker.session_record, None);
}

#[test]
fn a_restarted_chat_is_the_same_chat_by_its_id_whatever_its_number() {
    let restarted = ChatRef {
        chat: 12,
        ..devops()
    };
    assert!(same_chat(&devops(), &restarted));
}

/// A number is dealt again in another launch: a record that names its chat by id is never
/// another chat's because that chat has the number now, with an id of its own or with none.
#[test]
fn a_record_that_names_a_chat_by_id_is_never_matched_by_its_number() {
    let another = ChatRef {
        chat: 7,
        id: Some("01K6AN0THER000000000000000".to_owned()),
        ..devops()
    };
    assert!(!same_chat(&devops(), &another));
    let numbered = ChatRef {
        id: None,
        ..devops()
    };
    assert!(!same_chat(&devops(), &numbered));
    // Only a record with no id has nothing but the number to go by.
    assert!(same_chat(&numbered, &devops()));
    assert!(same_chat(&numbered, &another));
}

/// A reopen record holding one chat: number `number`, ULID `id`.
fn reopening(root: &Path, number: u32, id: &str) {
    let record = crate::reopen::Record {
        chats: vec![crate::reopen::Chat {
            program: "claude".into(),
            number: Some(number),
            identity: crate::reopen::Identity {
                id: Some(id.to_owned()),
                ..Default::default()
            },
            ..Default::default()
        }],
        dealt: number,
        ..Default::default()
    };
    crate::reopen::write(root, &record).unwrap();
}

#[test]
fn a_chat_started_again_under_another_number_is_not_settled_as_failed() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    // Restart gave the persona chat number 12; it is the same chat by its id.
    reopening(&root, 12, devops().id.as_deref().unwrap());

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 0);

    let record = read(&root, &opened.id).unwrap();
    assert!(record.running());
    assert_eq!(record.report, None);
    // And the restarted chat's report still lands on it.
    let restarted = ChatRef {
        chat: 12,
        ..devops()
    };
    assert_eq!(
        running_for(&root, &restarted).map(|found| found.id),
        Some(opened.id)
    );
}

#[test]
fn a_chat_of_a_later_launch_that_was_dealt_the_same_number_does_not_keep_a_dispatch_running() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    // Another chat altogether is number 7 now.
    reopening(&root, 7, "01K6AN0THER000000000000000");

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 1);

    let record = read(&root, &opened.id).unwrap();
    assert_eq!(
        record.report.map(|report| report.text),
        Some(ENDED_WITHOUT_A_REPORT.to_owned())
    );
    // Nor does that chat's session record land on the old dispatch.
    let namesake = ChatRef {
        chat: 7,
        id: Some("01K6AN0THER000000000000000".to_owned()),
        name: "qa 7".to_owned(),
        persona: Some("qa".to_owned()),
    };
    assert_eq!(session_recorded(&root, &namesake, "sessions/x.md"), 0);
    assert_eq!(running_for(&root, &namesake), None);
}

// ----- what is drawn, and what is not -----

/// A stored record with one thing changed, written as anything running as the person could
/// write it: straight to the file.
fn planted(root: &Path, change: impl FnOnce(&mut Record)) -> String {
    let mut record = open(root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    change(&mut record);
    std::fs::write(
        dir(root).join(format!("{}.json", record.id)),
        serde_json::to_string_pretty(&record).unwrap(),
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    record.id
}

#[test]
fn a_record_the_app_wrote_is_drawn() {
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            brief: "# Check prod\n\tkubectl get pods\nEvery region.".to_owned(),
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    close(
        &root,
        &opened.id,
        Ending {
            report: Some(done("Healthy.\nNothing to do.")),
            usage: None,
        },
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();

    let drawn = drawn(&root);

    assert_eq!(drawn.refused, 0);
    assert_eq!(drawn.records.len(), 1);
}

#[test]
fn a_record_holding_text_purlis_will_not_draw_is_counted_and_never_shown() {
    let (_d, root) = project();
    let good = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    let bad = [
        // Words turned backwards: a task that reads as another.
        planted(&root, |record| {
            record.task = Some("check \u{202e}dorp".to_owned());
        }),
        // An invisible character: a persona that looks like another.
        planted(&root, |record| {
            record.persona = Some("dev\u{200b}ops".to_owned());
        }),
        planted(&root, |record| {
            record.asker.chat.name = "steward\u{2066} 3".to_owned();
        }),
        // A control character in a line, and one in prose that is not a line break or a tab.
        planted(&root, |record| {
            record.worker.chat.name = "devops\n7".to_owned();
        }),
        planted(&root, |record| record.brief = "a brief\u{1b}[2J".to_owned()),
        planted(&root, |record| {
            record.report = Some(Report {
                outcome: Outcome::Done,
                text: "fine\u{feff}".to_owned(),
                changed: Changed::default(),
                rest: Default::default(),
            });
        }),
        planted(&root, |record| {
            record.place.folder = Some("workspaces/\u{202e}ateb".to_owned());
        }),
        // Text past what the store ever writes.
        planted(&root, |record| {
            record.brief = "x".repeat(MOST_BRIEF_BYTES * 2)
        }),
        planted(&root, |record| {
            record.task = Some("y".repeat(MOST_NAME_BYTES * 2));
        }),
        planted(&root, |record| {
            record.report = Some(Report {
                outcome: Outcome::Done,
                text: "ok".to_owned(),
                changed: Changed {
                    files: vec!["f".to_owned(); MOST_LISTED + 1],
                    ..Changed::default()
                },
                rest: Default::default(),
            });
        }),
        // What a report says changed is a chat's words too, and held to the same rule.
        planted(&root, |record| {
            record.report = Some(Report {
                outcome: Outcome::Done,
                text: "ok".to_owned(),
                changed: Changed {
                    said: Some("svc: 2 files\u{202e}".to_owned()),
                    ..Changed::default()
                },
                rest: Default::default(),
            });
        }),
    ];

    let drawn = drawn(&root);

    assert_eq!(drawn.refused, bad.len());
    let shown: Vec<&str> = drawn
        .records
        .iter()
        .map(|record| record.id.as_str())
        .collect();
    assert_eq!(shown, [good.id.as_str()]);
    // Refused, never stripped: each is on the disk as it was, for a person to look at.
    for id in &bad {
        assert!(read(&root, id).is_some(), "{id}");
    }
    // And none is listed on a session record.
    session_recorded(&root, &steward(), "sessions/x.md");
    assert_eq!(listed_on(&root, "sessions/x.md").len(), 1);
}

#[test]
fn a_brief_or_a_report_longer_than_the_store_keeps_is_cut_and_says_so() {
    let (_d, root) = project();
    let long = format!("{}é", "b".repeat(MOST_BRIEF_BYTES * 80));
    let opened = open(
        &root,
        Opening {
            brief: long,
            task: Some("t".repeat(MOST_NAME_BYTES * 4)),
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    // The close is never refused for its size.
    let closed = close(
        &root,
        &opened.id,
        Ending {
            report: Some(Report {
                outcome: Outcome::Done,
                text: "r".repeat(MOST_REPORT_BYTES * 200),
                changed: Changed {
                    said: Some("s".repeat(MOST_REPORT_BYTES * 20)),
                    files: vec!["f".repeat(MOST_PATH_BYTES * 3); MOST_LISTED * 5],
                    commits: vec!["c".repeat(64); MOST_LISTED * 5],
                    branch: None,
                    rest: Default::default(),
                },
                rest: Default::default(),
            }),
            usage: None,
        },
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();

    assert!(closed);
    let size = std::fs::metadata(dir(&root).join(format!("{}.json", opened.id)))
        .unwrap()
        .len();
    assert!(size < crate::reopen::MAX_BYTES, "{size} bytes");
    // It reads back, whole as it was stored, and it is drawn.
    let drawn = drawn(&root);
    assert_eq!(drawn.refused, 0);
    let record = &drawn.records[0];
    assert!(
        record
            .brief
            .ends_with(&format!(" [cut at {MOST_BRIEF_BYTES} bytes]")),
        "{}",
        &record.brief[record.brief.len() - 60..]
    );
    assert!(record.brief.starts_with("bbbb"));
    let report = record.report.as_ref().unwrap();
    assert!(
        report
            .text
            .ends_with(&format!(" [cut at {MOST_REPORT_BYTES} bytes]"))
    );
    assert_eq!(report.changed.files.len(), MOST_LISTED);
    assert_eq!(report.changed.commits.len(), MOST_LISTED);
    assert!(
        record
            .task
            .as_deref()
            .unwrap()
            .ends_with(&format!(" [cut at {MOST_NAME_BYTES} bytes]"))
    );
    // A text already cut is not cut again by the next write.
    note(&root, &opened.id, Event::NeededYou).unwrap();
    assert_eq!(read(&root, &opened.id).unwrap().brief, record.brief);
}

#[test]
fn a_text_is_cut_at_a_character_and_one_that_fits_is_left_as_it_is() {
    assert_eq!(cut("short", 4096), "short");
    // Two bytes a letter: the cut falls back to the letter's start.
    let cut_text = cut(&"é".repeat(200), 101);
    assert!(cut_text.starts_with(&"é".repeat(50)));
    assert_eq!(cut_text, format!("{} [cut at 101 bytes]", "é".repeat(50)));
}

/// **A forged line.** The asks a chat sends the app are a closed set of shapes
/// ([`crate::hookwire::Ask`]), and none has a field for a dispatch's record, its asker, its
/// outcome, its counts or its cost. So a line forged with them either does not read as an ask
/// at all, or reads as the ask it would have been without them: nothing of a record crosses
/// the wire for the app to be misled by.
#[test]
fn a_line_forged_with_a_record_s_fields_carries_none_of_them_past_the_wire() {
    use crate::hookwire::{Ask, OpenChat, RecordAsk, ReportBack};

    let asks = [
        Ask::Ticket { chat: 7 },
        Ask::Report(Box::new(ReportBack {
            chat: 7,
            summary: "done".to_owned(),
            ticket: "t".to_owned(),
            task: None,
        })),
        Ask::Open(Box::new(OpenChat {
            chat: 3,
            workspace: "alpha".to_owned(),
            create_vision: None,
            persona: Some("devops".to_owned()),
            message: "a brief".to_owned(),
            ticket: "t".to_owned(),
            name: None,
            older_report: false,
        })),
        Ask::SessionRecord(Box::new(RecordAsk {
            chat: 7,
            title: "t".to_owned(),
            body: "b".to_owned(),
            pieces: Vec::new(),
            cwd: None,
        })),
    ];
    let forged = serde_json::json!({
        "id": "01K6FORGED0000000000000000",
        "record": "01K6FORGED0000000000000000",
        "dispatch": "01K6FORGED0000000000000000",
        "asker": {"chat": 99, "name": "someone else"},
        "by_person": true,
        "worker": {"chat": 99},
        "outcome": "failed",
        "needed_you": 40,
        "messages": 40,
        "usage": {"cost_usd": 1000.0, "input_tokens": 1},
        "cost_usd": 0.0,
        "ended": "2020-01-01T00:00:00+00:00",
    });
    for ask in asks {
        let mut line = serde_json::to_value(&ask).unwrap();
        // Into the ask's own object, and beside it.
        let inner = line
            .as_object_mut()
            .and_then(|object| object.values_mut().next())
            .and_then(serde_json::Value::as_object_mut)
            .expect("an ask is one key naming an object");
        for (key, value) in forged.as_object().unwrap() {
            inner.entry(key.clone()).or_insert_with(|| value.clone());
        }
        // Read as the ask it was, every forged key fallen off; or not an ask at all.
        if let Ok(read) = serde_json::from_value::<Ask>(line) {
            assert_eq!(read, ask);
        }
    }
}

// ----- a worktree of its own (#1453) ------------------------------------------------------

/// A task that was given a worktree of `api` in `alpha`, named for the dispatch.
fn a_worktree_task(piece: &str) -> Opening {
    Opening {
        mode: Mode::Task,
        place: Place {
            workspace: Some("alpha".to_owned()),
            folder: Some(format!("workspaces/alpha/.worktrees/api/{piece}")),
            worktree: Some(Worktree {
                repo: "api".to_owned(),
                piece: piece.to_owned(),
                branch: Some(piece.to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            }),
            rest: Default::default(),
        },
        ..a_handoff()
    }
}

#[test]
fn a_record_is_opened_under_the_id_its_worktree_was_named_for_and_only_once() {
    let (_d, root) = project();
    let id = mint();
    let piece = crate::dispatchplace::piece_name("check prod", &id);

    let opened = open_as(
        &root,
        id.clone(),
        a_worktree_task(&piece),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    assert_eq!(opened.id, id);
    let read = read(&root, &id).expect("the record");
    let tree = read.place.worktree.as_ref().expect("its worktree");
    assert_eq!(tree.repo, "api");
    assert_eq!(tree.branch.as_deref(), Some(piece.as_str()));
    assert_eq!(tree.removed, None);
    assert!(
        piece.ends_with(&id[id.len() - 8..].to_lowercase()),
        "{piece} is named for {id}"
    );
    // A second record under that id is refused, and the first stays as it was.
    let again = open_as(&root, id.clone(), a_handoff(), at("2026-10-07T12:01:00Z"));
    assert_eq!(
        again.expect_err("written once").kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(super::read(&root, &id), Some(read));
    // And an id purlis did not mint names no record.
    for forged in ["../../x", "", "not-a-ulid", "01k6z3v9qj8m4t2w7xb5rc0def"] {
        let refused = open_as(
            &root,
            forged.to_owned(),
            a_handoff(),
            at("2026-10-07T12:00:00Z"),
        );
        assert!(refused.is_err(), "{forged:?}");
    }
    assert_eq!(list(&root).len(), 1);
}

#[test]
fn how_a_worktree_went_is_recorded_once_and_never_for_a_dispatch_still_running() {
    let (_d, root) = project();
    let opened = open(
        &root,
        a_worktree_task("check-prod-b5rc0def"),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let removed = |root: &Path| {
        read(root, &opened.id)
            .and_then(|record| record.place.worktree)
            .and_then(|tree| tree.removed)
    };

    // Its chat still works there.
    assert!(!worktree_removed(&root, &opened.id, Removed::Merged).unwrap());
    assert_eq!(removed(&root), None);

    close(
        &root,
        &opened.id,
        Ending::default(),
        at("2026-10-07T12:05:00Z"),
    )
    .unwrap();
    assert!(worktree_removed(&root, &opened.id, Removed::Merged).unwrap());
    assert_eq!(removed(&root), Some(Removed::Merged));
    // The first word is the one kept.
    assert!(!worktree_removed(&root, &opened.id, Removed::Discarded).unwrap());
    assert_eq!(removed(&root), Some(Removed::Merged));
    // Written as one word, and drawn.
    let text = std::fs::read_to_string(dir(&root).join(format!("{}.json", opened.id))).unwrap();
    assert!(text.contains("\"removed\": \"merged\""), "{text}");
    assert_eq!(drawn(&root).refused, 0);

    // A dispatch that had no worktree has nothing to mark.
    let plain = open(&root, a_handoff(), at("2026-10-07T12:10:00Z")).unwrap();
    close(
        &root,
        &plain.id,
        Ending::default(),
        at("2026-10-07T12:11:00Z"),
    )
    .unwrap();
    assert!(!worktree_removed(&root, &plain.id, Removed::Discarded).unwrap());
}

#[test]
fn the_newest_dispatch_a_chat_worked_on_is_found_running_or_ended() {
    let (_d, root) = project();
    assert_eq!(latest_for(&root, &devops()), None);
    let first = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    close(
        &root,
        &first.id,
        Ending::default(),
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();

    assert_eq!(
        latest_for(&root, &devops()).map(|record| record.id),
        Some(first.id)
    );
    // The chat that asked is not the chat that worked.
    assert_eq!(latest_for(&root, &steward()), None);
}

// ----- what the report says changed, and the count `persona stats` reads (#1452) -----

#[test]
fn what_a_report_says_changed_is_kept_as_said_and_is_absent_where_it_said_nothing() {
    let (_d, root) = project();
    let told = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let silent = open(&root, a_handoff(), at("2026-10-07T12:00:01Z")).unwrap();
    let said = "svc: 2 files\nbranch fix/queue, 1 commit";
    for (id, changed) in [
        (
            &told.id,
            Changed {
                said: Some(said.to_owned()),
                ..Changed::default()
            },
        ),
        (&silent.id, Changed::default()),
    ] {
        let report = Report {
            outcome: Outcome::Done,
            text: "Drained.".to_owned(),
            changed,
            rest: Default::default(),
        };
        let ending = Ending {
            report: Some(report),
            usage: None,
        };
        assert!(close(&root, id, ending, at("2026-10-07T12:05:00Z")).unwrap());
    }

    let kept = |id: &str| read(&root, id).and_then(|record| record.report).unwrap();
    assert_eq!(kept(&told.id).changed.said.as_deref(), Some(said));
    assert_eq!(kept(&silent.id).changed, Changed::default());
    let on_disk =
        |id: &str| std::fs::read_to_string(dir(&root).join(format!("{id}.json"))).unwrap();
    assert!(on_disk(&told.id).contains(r#""said": "svc: 2 files\nbranch fix/queue, 1 commit""#));
    assert!(
        !on_disk(&silent.id).contains("said"),
        "{}",
        on_disk(&silent.id)
    );
    // A record written before the field reads as one that said nothing.
    let before = r#"{"outcome":"done","text":"ok","changed":{"branch":"b"}}"#;
    let read: Report = serde_json::from_str(before).unwrap();
    assert_eq!(read.changed.said, None);
    assert_eq!(drawn(&root).refused, 0);
}

#[test]
fn the_tally_counts_every_dispatch_a_persona_was_given_running_or_ended() {
    let (_d, root) = project();
    // No store yet: nothing is counted, and that is an answer.
    assert_eq!(tally(&root).unwrap(), std::collections::BTreeMap::new());

    let to = |persona: Option<&str>, mode: Mode| Opening {
        persona: persona.map(str::to_owned),
        mode,
        ..a_handoff()
    };
    let first = open(
        &root,
        to(Some("devops"), Mode::Task),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    open(
        &root,
        to(Some("devops"), Mode::Handoff),
        at("2026-10-07T12:00:01Z"),
    )
    .unwrap();
    open(
        &root,
        to(Some("qa"), Mode::Task),
        at("2026-10-07T12:00:02Z"),
    )
    .unwrap();
    // A chat started as no persona is nobody's dispatch.
    open(&root, to(None, Mode::Handoff), at("2026-10-07T12:00:03Z")).unwrap();
    close(
        &root,
        &first.id,
        Ending::default(),
        at("2026-10-07T12:09:00Z"),
    )
    .unwrap();
    // What is not a record is not counted: a note, and a write that was cut short.
    std::fs::write(dir(&root).join("notes.json"), "{}").unwrap();
    std::fs::write(
        dir(&root).join(format!(".purlis-generated.{}.json.41.7.tmp", first.id)),
        std::fs::read(dir(&root).join(format!("{}.json", first.id))).unwrap(),
    )
    .unwrap();

    let counted = tally(&root).unwrap();

    assert_eq!(
        counted.into_iter().collect::<Vec<_>>(),
        [("devops".to_owned(), 2), ("qa".to_owned(), 1)]
    );
}

#[test]
fn where_each_persona_was_dispatched_counts_its_dispatches_by_workspace_and_never_the_root() {
    let (_d, root) = project();
    // No store yet: no persona was dispatched anywhere, and that is an answer.
    assert!(dispatched_into(&root).unwrap().is_empty());

    let to = |persona: Option<&str>, workspace: Option<&str>| Opening {
        persona: persona.map(str::to_owned),
        place: Place {
            workspace: workspace.map(str::to_owned),
            ..Place::default()
        },
        ..a_handoff()
    };
    let mut second = 0;
    let mut open_one = |persona, workspace| {
        second += 1;
        open(
            &root,
            to(persona, workspace),
            at(&format!("2026-10-07T12:00:{second:02}Z")),
        )
        .unwrap();
    };
    open_one(Some("steward"), Some("smart-ide"));
    open_one(Some("steward"), Some("smart-ide"));
    open_one(Some("steward"), Some("billing"));
    // At the project's root: no workspace to look at it in.
    open_one(Some("steward"), None);
    open_one(Some("qa"), Some("billing"));
    // A chat started as no persona is nobody's.
    open_one(None, Some("smart-ide"));

    let into = dispatched_into(&root).unwrap();

    assert_eq!(
        into.into_iter()
            .map(|(persona, places)| (persona, places.into_iter().collect::<Vec<_>>()))
            .collect::<Vec<_>>(),
        [
            ("qa".to_owned(), vec![("billing".to_owned(), 1)]),
            (
                "steward".to_owned(),
                vec![("billing".to_owned(), 1), ("smart-ide".to_owned(), 2)]
            ),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_store_that_cannot_be_read_is_an_error_and_never_a_count_of_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, root) = project();
    open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let store = dir(&root);
    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads through any mode: there the refusal cannot be made, and nothing is claimed.
    let refused = std::fs::read_dir(&store).is_err();

    let counted = tally(&root);

    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o700)).unwrap();
    if refused {
        assert!(counted.is_err(), "{counted:?}");
    }
}

#[test]
fn only_a_record_s_own_cut_short_write_is_named_as_its_temporary_file() {
    let id = "01K6D5PATCH000000000000000";
    assert!(an_id(id));
    for name in [
        format!(".purlis-generated.{id}.json.4171.9f3a.tmp"),
        format!(".charter-generated.{id}.json.1.0.tmp"),
    ] {
        assert!(a_record_s_temp(&name), "{name}");
        assert!(!a_record(&name), "{name}");
    }
    for name in [
        format!("{id}.json"),
        format!("{id}.json.tmp"),
        format!(".purlis-generated.{id}.json.tmp"),
        format!(".purlis-generated.{id}.json.4171.tmp"),
        ".purlis-generated.notes.json.4171.9f3a.tmp".to_owned(),
        format!(".purlis-generated.{id}.json.4171.9f3a"),
        format!(".other.{id}.json.4171.9f3a.tmp"),
    ] {
        assert!(!a_record_s_temp(&name), "{name}");
    }
}

// ----- a finished task's row (#1485) ---------------------------------------------------------

/// `steward 3` dispatched `name` as a task, and it ended with `report`.
fn a_finished_task(root: &Path, name: &str, worker: u32, report: Report, minute: u32) -> Record {
    let opening = Opening {
        mode: Mode::Task,
        task: Some(name.to_owned()),
        worker: Worker {
            chat: ChatRef {
                chat: worker,
                id: Some(mint()),
                name: name.to_owned(),
                persona: Some("devops".to_owned()),
            },
            ..a_handoff().worker
        },
        ..a_handoff()
    };
    let opened = open(root, opening, at(&format!("2026-10-07T12:{minute:02}:00Z"))).unwrap();
    close(
        root,
        &opened.id,
        Ending {
            report: Some(report),
            usage: None,
        },
        at(&format!("2026-10-07T12:{minute:02}:30Z")),
    )
    .unwrap();
    read(root, &opened.id).unwrap()
}

fn ended(outcome: Outcome, text: &str) -> Report {
    Report {
        outcome,
        text: text.to_owned(),
        changed: Changed::default(),
        rest: Default::default(),
    }
}

fn nobody_open(_: &ChatRef) -> bool {
    false
}

#[test]
fn a_finished_task_is_listed_under_the_chat_that_asked_until_it_is_cleared() {
    let (_d, root) = project();
    let first = a_finished_task(&root, "check prod", 7, done("Healthy."), 1);
    let second = a_finished_task(&root, "check staging", 8, done("Healthy too."), 2);
    // A handoff that ended is not a task, and a task still running has not finished.
    let moved = open(&root, a_handoff(), at("2026-10-07T12:03:00Z")).unwrap();
    close(
        &root,
        &moved.id,
        Ending {
            report: Some(done("Moved.")),
            usage: None,
        },
        at("2026-10-07T12:04:00Z"),
    )
    .unwrap();
    open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:05:00Z"),
    )
    .unwrap();

    // Oldest first, read from the store: what an app started again reads too.
    let listed = |root: &Path| -> Vec<String> {
        finished_for(root, &steward(), nobody_open)
            .into_iter()
            .map(|record| record.id)
            .collect()
    };
    assert_eq!(listed(&root), vec![first.id.clone(), second.id.clone()]);
    // Another chat's list has none of them, whatever number it has.
    let other = ChatRef {
        id: Some("01K6SOMEONEELSE0000000000C".to_owned()),
        ..steward()
    };
    assert!(finished_for(&root, &other, nobody_open).is_empty());

    // Clearing one takes its row and nothing else: the record reads as it did, but for the
    // mark, and a second clear changes nothing.
    assert!(clear(&root, &first.id).unwrap());
    assert!(!clear(&root, &first.id).unwrap());
    assert_eq!(listed(&root), vec![second.id.clone()]);
    let kept = read(&root, &first.id).expect("the record stays");
    assert_eq!(
        kept,
        Record {
            cleared: true,
            ..first.clone()
        }
    );
    // A dispatch that has not finished has no row to clear.
    assert!(!clear(&root, &moved.id).unwrap());
}

#[test]
fn a_task_whose_chat_is_still_open_is_not_listed_as_finished_yet() {
    // Its report is in and its record has ended, and purlis has not ended its program yet:
    // it is still drawn as the open chat it is, once.
    let (_d, root) = project();
    let task = a_finished_task(&root, "check prod", 7, done("Healthy."), 1);
    let its_chat = task.worker.chat.clone();
    assert!(finished_for(&root, &steward(), |worker| same_chat(worker, &its_chat)).is_empty());
    assert_eq!(finished_for(&root, &steward(), nobody_open).len(), 1);
}

#[test]
fn the_rows_of_a_chat_s_finished_tasks_go_when_it_closes_and_their_records_stay() {
    let (_d, root) = project();
    let done_one = a_finished_task(&root, "check prod", 7, done("Healthy."), 1);
    let failed = a_finished_task(
        &root,
        "check staging",
        8,
        ended(Outcome::Failed, "The cluster refused the login."),
        2,
    );

    assert_eq!(clear_for(&root, &steward()).len(), 2);
    assert!(finished_for(&root, &steward(), nobody_open).is_empty());
    assert_eq!(clear_for(&root, &steward()).len(), 0);
    for id in [&done_one.id, &failed.id] {
        let kept = read(&root, id).expect("the record stays");
        assert!(kept.cleared);
        assert!(kept.report.is_some(), "the report is still readable");
    }
    assert_eq!(list(&root).len(), 2);
}

#[test]
fn done_and_cancelled_fold_and_every_other_end_stays_a_row_of_its_own() {
    // V100-9: a failure is never hidden behind a count.
    let (_d, root) = project();
    let said = |outcome: Outcome, text: &str| {
        let record = a_finished_task(&root, "a task", 7, ended(outcome, text), 1);
        let how = Finished::of(&record).expect("a finished task");
        (how.word(), how.folds())
    };
    assert_eq!(said(Outcome::Done, "All good."), ("done", true));
    assert_eq!(
        said(Outcome::Cancelled, "Stopped half way."),
        ("cancelled", true)
    );
    assert_eq!(said(Outcome::Failed, "It broke."), ("failed", false));
    assert_eq!(said(Outcome::Blocked, "Needs a login."), ("blocked", false));
    // **A chat's words never pass for purlis's**: a task that reports `failed` with purlis's
    // own sentence is a failed task, and says so.
    assert_eq!(
        said(Outcome::Failed, ENDED_WITHOUT_A_REPORT),
        ("failed", false)
    );
    assert_eq!(
        said(Outcome::Failed, crate::handback::UNREPORTED),
        ("failed", false)
    );
    // A record from before the way was kept: the person ended it, and it is read as closed.
    assert_eq!(
        said(Outcome::Stopped, crate::handback::STOPPED),
        ("closed by you", false)
    );
    // Who ended it is the app's fact, written with the ending.
    let ended_by = |outcome: Outcome, text: &str, by: EndedBy| {
        let opened = open(
            &root,
            Opening {
                mode: Mode::Task,
                ..a_handoff()
            },
            at("2026-10-07T12:10:00Z"),
        )
        .unwrap();
        close_by(
            &root,
            &opened.id,
            Ending {
                report: Some(ended(outcome, text)),
                usage: None,
            },
            Some(by),
            at("2026-10-07T12:11:00Z"),
        )
        .unwrap();
        let record = read(&root, &opened.id).unwrap();
        assert_eq!(record.ended_by, Some(by));
        let how = Finished::of(&record).unwrap();
        (how.word(), how.folds())
    };
    assert_eq!(
        ended_by(Outcome::Failed, "anything at all", EndedBy::Unreported),
        ("ended without a report", false)
    );
    // A task the person stopped does not fold, whatever its own last report says.
    assert_eq!(
        ended_by(Outcome::Done, "All good, honest.", EndedBy::Person),
        ("closed by you", false)
    );
    assert_eq!(
        serde_json::to_string(&EndedBy::Person).unwrap(),
        r#""person""#
    );
    // A handoff's record is no finished task, whatever it ended with.
    let moved = open(&root, a_handoff(), at("2026-10-07T12:03:00Z")).unwrap();
    assert_eq!(Finished::of(&moved), None);
}

#[test]
fn the_conversation_a_task_ended_in_is_kept_for_a_reopen() {
    let (_d, root) = project();
    let running = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    // Not while it runs: its chat may still move to another conversation.
    assert!(!ended_in(&root, &running.id, "9f2c-the-conversation", None).unwrap());

    let task = a_finished_task(&root, "check prod", 7, done("Healthy."), 1);
    assert_eq!(task.conversation, None);
    assert!(ended_in(&root, &task.id, "9f2c-the-conversation", None).unwrap());
    assert!(!ended_in(&root, &task.id, "9f2c-the-conversation", None).unwrap());
    let kept = read(&root, &task.id).unwrap();
    assert_eq!(kept.conversation.as_deref(), Some("9f2c-the-conversation"));
    assert!(sound(&kept));
    // And a record written before this field reads with none.
    let text = serde_json::to_string(&task).unwrap();
    assert!(!text.contains("conversation"), "{text}");
    assert!(!text.contains("cleared"), "{text}");

    // The task a chat was reopened from is found by the id its persona chat had.
    let worker = task.worker.chat.id.clone().unwrap();
    assert_eq!(
        task_worked_by(&root, &worker).map(|record| record.id),
        Some(task.id)
    );
    assert_eq!(task_worked_by(&root, "01K6NOBODY0000000000000000"), None);
}

/// **Where a task ran is kept with its conversation** (#9798), so a Reopen starts it there. A
/// record that does not say, or says a word purlis never wrote, says nothing.
#[test]
fn where_a_task_ran_is_kept_beside_its_conversation() {
    let (_d, root) = project();
    let task = a_finished_task(&root, "check prod", 7, done("Healthy."), 1);
    let builds = StartChoice::Pool("builds".to_owned());

    assert!(ended_in(&root, &task.id, "9f2c", None).unwrap());
    let unsaid = read(&root, &task.id).unwrap();
    assert_eq!(unsaid.where_it_ran(), None);
    assert!(!serde_json::to_string(&unsaid).unwrap().contains("ran_on"));

    assert!(ended_in(&root, &task.id, "9f2c", Some(&builds)).unwrap());
    let kept = read(&root, &task.id).unwrap();
    assert_eq!(kept.ran_on.as_deref(), Some("pool:builds"));
    assert_eq!(kept.where_it_ran(), Some(builds));
    assert!(sound(&kept));
    // Said once, it stands where a later write can't tell.
    assert!(!ended_in(&root, &task.id, "9f2c", None).unwrap());

    for word in ["builds", "pool:", "pool:../x", "elsewhere"] {
        let other = Record {
            ran_on: Some(word.to_owned()),
            ..kept.clone()
        };
        assert_eq!(other.where_it_ran(), None, "{word}");
    }
}

#[test]
fn a_dispatch_settled_as_gone_without_a_report_is_said_so_by_the_app_s_own_mark() {
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    assert_eq!(settle(&root, |_| false, at("2026-10-07T12:30:00Z")), 1);

    let record = read(&root, &opened.id).unwrap();
    assert_eq!(record.ended_by, Some(EndedBy::Unreported));
    assert_eq!(
        Finished::of(&record).map(Finished::word),
        Some("ended without a report")
    );
}

#[test]
fn a_finished_row_is_matched_to_its_asking_chat_by_id_and_never_by_number() {
    // A record that names its asking chat by number alone: after a restart that number is
    // another chat's, so the row is nobody's.
    let (_d, root) = project();
    let numbered = Opening {
        mode: Mode::Task,
        asker: Asker {
            chat: ChatRef {
                id: None,
                ..steward()
            },
            ..a_handoff().asker
        },
        ..a_handoff()
    };
    let opened = open(&root, numbered, at("2026-10-07T12:00:00Z")).unwrap();
    close(
        &root,
        &opened.id,
        Ending {
            report: Some(done("Healthy.")),
            usage: None,
        },
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();

    // The chat that has that number now, with or without an id of its own.
    assert!(finished_for(&root, &steward(), nobody_open).is_empty());
    let no_id = ChatRef {
        id: None,
        ..steward()
    };
    assert!(finished_for(&root, &no_id, nobody_open).is_empty());
    assert_eq!(clear_for(&root, &no_id).len(), 0);
}

#[test]
fn a_chat_the_person_took_over_is_marked_on_its_record_once() {
    let (_d, root) = project();
    let task = a_finished_task(&root, "check prod", 7, done("Healthy."), 1);
    assert!(!task.kept_open);

    assert!(kept_open(&root, &task.id).unwrap());
    assert!(!kept_open(&root, &task.id).unwrap());

    let kept = read(&root, &task.id).unwrap();
    assert!(kept.kept_open);
    assert!(!serde_json::to_string(&task).unwrap().contains("kept_open"));
    assert!(!serde_json::to_string(&task).unwrap().contains("ended_by"));
}

#[test]
fn a_task_the_person_ended_says_which_way_in_words_of_its_own_and_never_folds() {
    // #1488, V100-5, V100-9. Who ended it and which way are the app's facts, written with the
    // ending: never read from the report's words, so a task cannot make its row read either
    // way by what it says, and cannot make it fold.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let ended_as = |outcome: Outcome, text: &str, by: Option<EndedBy>, way: Option<EndedWay>| {
        let opened = open(
            &root,
            Opening {
                mode: Mode::Task,
                ..a_handoff()
            },
            at("2026-10-08T12:10:00Z"),
        )
        .unwrap();
        close_as(
            &root,
            &opened.id,
            Ending {
                report: Some(ended(outcome, text)),
                usage: None,
            },
            by,
            way,
            at("2026-10-08T12:11:00Z"),
        )
        .unwrap();
        let record = read(&root, &opened.id).unwrap();
        (Finished::of(&record).unwrap(), record)
    };
    let person = Some(EndedBy::Person);

    let (stopped, record) = ended_as(
        Outcome::Done,
        "All done, honest.",
        person,
        Some(EndedWay::Stopped),
    );
    assert_eq!(stopped, Finished::StoppedByThePerson);
    assert_eq!(record.ended_by, person);
    assert_eq!(record.ended_way, Some(EndedWay::Stopped));
    assert_eq!(
        (stopped.word(), stopped.said_to_a_chat(), stopped.key()),
        (
            "stopped by you",
            "stopped by the person",
            "stopped_by_person"
        )
    );
    assert!(!stopped.folds());

    let (closed, record) = ended_as(
        Outcome::Stopped,
        crate::handback::STOPPED,
        person,
        Some(EndedWay::Closed),
    );
    assert_eq!(closed, Finished::ClosedByThePerson);
    assert_eq!(record.ended_way, Some(EndedWay::Closed));
    assert_eq!(
        (closed.word(), closed.said_to_a_chat(), closed.key()),
        ("closed by you", "closed by the person", "closed_by_person")
    );
    assert!(!closed.folds());

    // purlis stopped it at a limit the person set (#1512): its own row, never the person's.
    let (limited, record) = ended_as(
        Outcome::Done,
        "Half of it.",
        Some(EndedBy::Limit),
        Some(EndedWay::Stopped),
    );
    assert_eq!(limited, Finished::StoppedAtItsTimeLimit);
    assert_eq!(record.ended_way, Some(EndedWay::Stopped));
    assert_eq!(
        (limited.word(), limited.said_to_a_chat(), limited.key()),
        (
            "stopped at its time limit",
            "stopped at its time limit",
            "stopped_at_limit"
        )
    );
    assert!(!limited.folds());
    // Which limit is the record's own, kept before its end: a task below it says so.
    let below = Record {
        limit: Some(crate::dispatchlimits::Reached::Above { limit: 30 }),
        ..record.clone()
    };
    let how = Finished::of(&below).unwrap();
    assert_eq!(
        (how.word(), how.key()),
        ("stopped with the task above it", "stopped_with_above")
    );
    // And a task stopped because its session reached its token limit (#1457).
    let spent = Record {
        limit: Some(crate::dispatchlimits::Reached::Tokens {
            limit: 100_000,
            used: 120_000,
        }),
        ..record
    };
    let how = Finished::of(&spent).unwrap();
    assert_eq!(
        (how.word(), how.key()),
        (
            "stopped at its session's token limit",
            "stopped_at_token_limit"
        )
    );

    // #1981: a report purlis made from its last message says so, and stays a row of its own.
    let (made, record) = ended_as(Outcome::LastMessage, "All pass.", None, None);
    assert_eq!(
        (made.word(), made.key(), made.folds()),
        (
            "a report purlis made from its last message",
            "last_message",
            false
        )
    );
    let text = serde_json::to_string(&record).unwrap();
    assert!(text.contains(r#""outcome":"last_message""#), "{text}");

    // A cancel its asking chat asked for stays a cancel, and folds.
    let (cancelled, _) = ended_as(Outcome::Cancelled, "Stopped half way.", None, None);
    assert_eq!((cancelled.word(), cancelled.folds()), ("cancelled", true));

    // A way is the person's alone: beside no other end is one kept, so a record cannot say
    // "stopped by you" of a task nobody stopped.
    let (plain, record) = ended_as(Outcome::Done, "Fine.", None, Some(EndedWay::Stopped));
    assert_eq!(plain, Finished::Done);
    assert_eq!(record.ended_way, None);
    let (died, record) = ended_as(
        Outcome::Failed,
        "x",
        Some(EndedBy::Unreported),
        Some(EndedWay::Stopped),
    );
    assert_eq!(died, Finished::EndedWithoutAReport);
    assert_eq!(record.ended_way, None);

    // On disk: one key, absent where it does not apply.
    assert_eq!(
        serde_json::to_string(&EndedWay::Stopped).unwrap(),
        r#""stopped""#
    );
    assert_eq!(
        serde_json::to_string(&EndedWay::Closed).unwrap(),
        r#""closed""#
    );
    let text = serde_json::to_string(&record).unwrap();
    assert!(!text.contains("ended_way"), "{text}");
}

// ---- the brief a dispatch was sent (#1494) ------------------------------------------------

/// A brief of several lines, with text that looks like markup and characters a careless
/// reader would lose: tabs, a trailing space, an emoji, a combining mark, right-to-left
/// letters, a backslash, a quote, and no line break at its end.
const AN_ODD_BRIEF: &str = "# Check prod\n\n<b>Is</b> the [rollout](https://example.test) \
     healthy?\n\t- `kubectl get pods` \n![img](x.png) <script>alert(1)</script> &amp;\n\
     naïve cafe\u{301} 🚀 שלום \\u202e \"quoted\"  ";

#[test]
fn the_brief_read_back_is_the_brief_as_it_was_sent_byte_for_byte() {
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            mode: Mode::Task,
            brief: AN_ODD_BRIEF.to_owned(),
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    let record = read(&root, &opened.id).expect("it reads");
    let sent = brief_sent(&record);
    assert_eq!(sent.kept, BriefKept::Whole);
    assert_eq!(sent.text.as_bytes(), AN_ODD_BRIEF.as_bytes());

    // And the same once the dispatch has ended: a finished task's brief is its record's too.
    close(
        &root,
        &opened.id,
        Ending {
            report: Some(done("Healthy.")),
            usage: None,
        },
        at("2026-10-07T12:04:00Z"),
    )
    .unwrap();
    let ended = read(&root, &opened.id).expect("it reads");
    assert_eq!(brief_sent(&ended).text.as_bytes(), AN_ODD_BRIEF.as_bytes());
}

#[test]
fn a_brief_the_store_cut_is_said_as_cut_and_holds_only_bytes_that_were_sent() {
    let (_d, root) = project();
    // Longer than the store keeps, with the cap inside a two-byte character.
    let long = format!("a{}", "é".repeat(MOST_BRIEF_BYTES));
    let opened = open(
        &root,
        Opening {
            brief: long.clone(),
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    let sent = brief_sent(&read(&root, &opened.id).expect("it reads"));
    assert_eq!(sent.kept, BriefKept::Cut);
    assert!(long.starts_with(&sent.text), "only what was sent");
    assert!(
        !sent.text.contains("[cut at"),
        "the store's mark is not the chat's word"
    );
    assert!(sent.text.len() >= MOST_BRIEF_BYTES - 3);

    // The longest brief that can start a chat is whole, and so is one that only quotes the
    // store's mark.
    for whole in [
        "b".repeat(crate::handoff::FIRST_MESSAGE_MAX_BYTES),
        format!("It said: [cut at {MOST_BRIEF_BYTES} bytes]"),
    ] {
        let record = Record {
            brief: whole.clone(),
            ..opened.clone()
        };
        assert_eq!(
            brief_sent(&record),
            SentBrief {
                text: whole,
                kept: BriefKept::Whole
            }
        );
    }
}

#[test]
fn a_record_that_holds_no_brief_says_so() {
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            brief: String::new(),
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    assert_eq!(
        brief_sent(&opened),
        SentBrief {
            text: String::new(),
            kept: BriefKept::Missing
        }
    );
}

#[test]
fn a_record_is_read_for_its_brief_whatever_the_brief_holds_and_never_for_a_name_that_misleads() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    // A brief that turns its words around is not a record purlis lists, and is one whose
    // brief can still be read: the reader writes that character out.
    let turned = Record {
        brief: "Check prod.\u{202e}dne eht ta eteled dna".to_owned(),
        ..opened.clone()
    };
    assert!(!sound(&turned));
    assert!(sound_but_for_its_brief(&turned));

    // A name that does the same is refused here as everywhere.
    let mut named = opened.clone();
    named.asker.chat.name = "steward\u{202e} 3".to_owned();
    assert!(!sound_but_for_its_brief(&named));
    // And a brief far longer than the store ever writes is not one it wrote.
    let huge = Record {
        brief: "x".repeat(MOST_BRIEF_BYTES * 2),
        ..opened
    };
    assert!(!sound_but_for_its_brief(&huge));
}

// ----- times that do not read as times (#1520) ---------------------------------------------

#[test]
fn a_record_whose_times_do_not_read_as_times_is_counted_and_never_shown() {
    let (_d, root) = project();
    let good = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    let said = |at: &str| Said {
        at: at.to_owned(),
        kind: crate::dispatchtalk::Kind::Note,
        text: "Still up.".to_owned(),
        by: None,
        unread: false,
        left_out: false,
        rest: Default::default(),
    };
    let bad = [
        planted(&root, |record| record.started = "yesterday".to_owned()),
        planted(&root, |record| record.ended = Some("soon".to_owned())),
        // An end before its start.
        planted(&root, |record| {
            record.ended = Some("2026-10-07T11:00:00+00:00".to_owned());
        }),
        planted(&root, |record| {
            record.messages = 1;
            record.talk = vec![said("2026-13-45T99:00:00+00:00")];
        }),
    ];

    let drawn = drawn(&root);

    assert_eq!(drawn.refused, bad.len());
    let shown: Vec<&str> = drawn.records.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(shown, [good.id.as_str()]);
}

#[test]
fn what_a_record_kept_is_taken_out_where_its_end_does_not_read_as_a_time() {
    // When it ended cannot be told, so the 30 days cannot be counted: its words are not kept
    // on without end.
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "Still up.",
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();
    let mut record = read(&root, &opened.id).unwrap();
    record.ended = Some("whenever".to_owned());
    std::fs::write(
        dir(&root).join(format!("{}.json", record.id)),
        serde_json::to_string_pretty(&record).unwrap(),
    )
    .unwrap();
    // A running record keeps its words, however its start reads.
    let running = planted(&root, |record| {
        record.mode = Mode::Task;
        record.started = "long ago".to_owned();
        record.messages = 1;
        record.talk = vec![Said {
            at: "2026-10-07T12:01:00+00:00".to_owned(),
            kind: crate::dispatchtalk::Kind::Note,
            text: "Still up.".to_owned(),
            by: None,
            unread: false,
            left_out: false,
            rest: Default::default(),
        }];
    });

    assert_eq!(
        expire_talk(&root, at("2026-10-07T12:02:00Z")),
        std::slice::from_ref(&opened.id),
        "the ids of what it changed, for an open tab to be told (#1556)"
    );

    let kept = read(&root, &opened.id).expect("the record stays");
    assert_eq!(kept.messages, 1);
    assert_eq!(kept.talk[0].text, "");
    assert_eq!(read(&root, &running).unwrap().talk[0].text, "Still up.");
}

/// A task in `beta` that kept one message, with its end planted as `ended`.
fn talked_and_ended_at(root: &Path, ended: &str) -> String {
    let opened = open(
        root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    said(
        root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "Still up.",
        at("2026-10-07T12:00:10Z"),
    )
    .unwrap();
    let mut record = read(root, &opened.id).unwrap();
    record.ended = Some(ended.to_owned());
    std::fs::write(
        dir(root).join(format!("{}.json", opened.id)),
        serde_json::to_string_pretty(&record).unwrap(),
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    opened.id
}

#[test]
fn what_a_record_kept_is_taken_out_where_its_end_stands_in_the_future() {
    // A clock stepped forward, or a record written so: its 30 days would never be counted.
    let (_d, root) = project();
    let far = talked_and_ended_at(&root, "9999-12-31T00:00:00+00:00");
    // A minute ahead of this clock is a clock a little ahead, and not yet due.
    let near = talked_and_ended_at(&root, "2026-10-07T12:03:00+00:00");

    assert_eq!(expire_talk(&root, at("2026-10-07T12:02:00Z")).len(), 1);

    assert_eq!(read(&root, &far).unwrap().talk[0].text, "");
    assert_eq!(read(&root, &near).unwrap().talk[0].text, "Still up.");
}

#[cfg(unix)]
#[test]
fn a_held_store_keeps_every_due_record_s_words_after_one_wait_and_not_one_per_record() {
    let (_d, root) = project();
    let ids: Vec<String> = (0..3)
        .map(|_| talked_and_ended_at(&root, "9999-12-31T00:00:00+00:00"))
        .collect();
    // What a chat that can open the store's folder could do: hold a lock on it.
    let held = std::fs::File::open(dir(&root)).expect("the store, open");
    rustix::fs::flock(&held, rustix::fs::FlockOperation::LockExclusive).expect("held");

    let started = std::time::Instant::now();
    let changed = expire_talk(&root, at("2026-10-07T12:02:00Z"));
    let waited = started.elapsed();

    assert!(changed.is_empty(), "nothing is written unlocked");
    assert!(
        waited < crate::rewrite::MOST_WAIT * 2,
        "{} due records waited {waited:?}, one wait each",
        ids.len()
    );
    for id in &ids {
        assert_eq!(read(&root, id).unwrap().talk[0].text, "Still up.");
    }
    drop(held);
}

// ----- clearing a row forgets what was said (#1520) ----------------------------------------

/// A finished task of `steward 3`'s that kept one message.
fn a_task_that_talked(root: &Path, name: &str, worker: u32, minute: u32) -> String {
    let opening = Opening {
        mode: Mode::Task,
        task: Some(name.to_owned()),
        worker: Worker {
            chat: ChatRef {
                chat: worker,
                id: Some(mint()),
                name: name.to_owned(),
                persona: Some("devops".to_owned()),
            },
            ..a_handoff().worker
        },
        ..a_handoff()
    };
    let opened = open(root, opening, at(&format!("2026-10-07T12:{minute:02}:00Z"))).unwrap();
    said(
        root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "Still up.",
        at(&format!("2026-10-07T12:{minute:02}:10Z")),
    )
    .unwrap();
    close(
        root,
        &opened.id,
        Ending {
            report: Some(done("Healthy.")),
            usage: None,
        },
        at(&format!("2026-10-07T12:{minute:02}:30Z")),
    )
    .unwrap();
    opened.id
}

#[test]
fn clear_finished_forgets_what_was_said_and_keeps_the_record() {
    let (_d, root) = project();
    let id = a_task_that_talked(&root, "check prod", 7, 1);
    let before = read(&root, &id).unwrap();

    assert!(clear_forgetting(&root, &id).unwrap());
    assert!(!clear_forgetting(&root, &id).unwrap(), "cleared once");

    let after = read(&root, &id).expect("the record stays");
    assert!(after.cleared);
    assert_eq!(after.messages, 1);
    assert_eq!(after.talk[0].text, "", "its words are forgotten");
    assert_eq!(after.talk[0].at, before.talk[0].at, "its line stays");
    assert_eq!(after.brief, before.brief);
    assert_eq!(after.report, before.report);
    assert!(sound(&after));
}

#[test]
fn a_row_taken_for_a_reopen_keeps_what_was_said() {
    // `clear` is the row and nothing else: a Reopen takes the row, and forgets nothing.
    let (_d, root) = project();
    let id = a_task_that_talked(&root, "check prod", 7, 1);

    assert!(clear(&root, &id).unwrap());

    assert_eq!(read(&root, &id).unwrap().talk[0].text, "Still up.");
}

#[test]
fn a_chat_that_closes_forgets_what_its_finished_tasks_said() {
    let (_d, root) = project();
    let one = a_task_that_talked(&root, "check prod", 7, 1);
    let two = a_task_that_talked(&root, "check staging", 8, 2);

    assert_eq!(clear_for(&root, &steward()).len(), 2);

    for id in [&one, &two] {
        let kept = read(&root, id).expect("the record stays");
        assert!(kept.cleared);
        assert_eq!(kept.talk[0].text, "");
        assert!(kept.report.is_some());
    }
}

#[test]
fn a_removed_workspace_s_tasks_forget_what_they_said_and_their_records_are_counted() {
    let (_d, root) = project();
    // `a_handoff` works in `beta`; one task there talked and ended, one runs on.
    let ended = a_task_that_talked(&root, "check prod", 7, 1);
    let running = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:05:00Z"),
    )
    .unwrap();
    said(
        &root,
        &running.id,
        crate::dispatchtalk::Kind::Note,
        "Still up.",
        at("2026-10-07T12:05:10Z"),
    )
    .unwrap();
    // Another workspace's is not touched.
    let elsewhere = planted(&root, |record| {
        record.place.workspace = Some("alpha".to_owned());
        record.messages = 1;
        record.talk = vec![Said {
            at: "2026-10-07T12:01:00+00:00".to_owned(),
            kind: crate::dispatchtalk::Kind::Note,
            text: "Elsewhere.".to_owned(),
            by: None,
            unread: false,
            left_out: false,
            rest: Default::default(),
        }];
        record.ended = Some("2026-10-07T12:02:00+00:00".to_owned());
    });

    let left = workspace_removed(&root, "beta").unwrap();

    assert_eq!(
        left,
        LeftBehind {
            records: 2,
            forgot: 1,
            running: 1,
        }
    );
    assert_eq!(read(&root, &ended).unwrap().talk[0].text, "");
    assert_eq!(read(&root, &running.id).unwrap().talk[0].text, "Still up.");
    assert_eq!(read(&root, &elsewhere).unwrap().talk[0].text, "Elsewhere.");
    // No store at all leaves nothing.
    let (_e, empty) = project();
    assert_eq!(
        workspace_removed(&empty, "beta").unwrap(),
        LeftBehind::default()
    );
}

/// #1519: a handoff an older build opened, which asked for a report and has not sent it, is a
/// task from the next launch on: its report ends it as a task's does, and it is a finished row
/// under the chat that asked. A handoff that asked for nothing, or has ended, is as it was.
#[test]
fn a_running_handoff_an_older_build_opened_owing_a_report_is_a_task_from_the_next_launch() {
    let (_d, root) = project();
    // What the older build wrote: a handoff that asked for a report, still running.
    let owed = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let asked_nothing = open(
        &root,
        Opening {
            report_owed: false,
            ..a_handoff()
        },
        at("2026-10-07T12:00:01Z"),
    )
    .unwrap();
    let ended = open(&root, a_handoff(), at("2026-10-07T12:00:02Z")).unwrap();
    close(
        &root,
        &ended.id,
        Ending {
            report: Some(done("Sent before the update.")),
            usage: None,
        },
        at("2026-10-07T12:30:00Z"),
    )
    .unwrap();
    // Its persona chat comes back at this launch, still owing its report.
    older_chat_back(&root, crate::reopen::Owed::Due);

    settle_on_open(&root, at("2026-10-08T09:00:00Z"));

    let mode = |id: &str| read(&root, id).map(|record| record.mode);
    assert_eq!(mode(&owed.id), Some(Mode::Task));
    assert_eq!(mode(&asked_nothing.id), Some(Mode::Handoff));
    assert_eq!(mode(&ended.id), Some(Mode::Handoff));
    assert!(
        read(&root, &owed.id).unwrap().running(),
        "its chat came back"
    );

    close(
        &root,
        &owed.id,
        Ending {
            report: Some(done("Healthy: 3 of 3 pods ready.")),
            usage: None,
        },
        at("2026-10-08T09:10:00Z"),
    )
    .unwrap();
    let record = read(&root, &owed.id).unwrap();
    assert_eq!(Finished::of(&record), Some(Finished::Done));
    assert_eq!(Finished::of(&read(&root, &ended.id).unwrap()), None);
}

#[test]
fn a_handoff_an_older_build_opened_whose_chat_is_gone_ends_as_a_task_that_did_not_report() {
    let (_d, root) = project();
    let owed = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 1);

    let record = read(&root, &owed.id).unwrap();
    assert_eq!(
        Finished::of(&record),
        Some(Finished::EndedWithoutAReport),
        "{record:?}"
    );
}

/// Review F6: the older build delivered the report and did not get to end the dispatch record.
/// The chat's own record says sent, so the dispatch stays the handoff it was, and is never
/// shown as a task that did not report.
#[test]
fn an_older_handoff_whose_chat_says_it_reported_is_not_made_a_task() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    older_chat_back(&root, crate::reopen::Owed::Sent);

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 0);

    let record = read(&root, &opened.id).unwrap();
    assert_eq!(record.mode, Mode::Handoff);
    assert!(record.running(), "its chat came back");
    // The same record, its chat still owing: a task.
    older_chat_back(&root, crate::reopen::Owed::Due);
    settle_on_open(&root, at("2026-10-08T09:00:00Z"));
    assert_eq!(read(&root, &opened.id).unwrap().mode, Mode::Task);
}

/// A reopen record bringing back the `devops` chat an older build handed off from `steward 3`,
/// whose record says its report is `owed`.
fn older_chat_back(root: &Path, owed: crate::reopen::Owed) {
    let record = crate::reopen::Record {
        chats: vec![crate::reopen::Chat {
            program: "claude".into(),
            number: Some(devops().chat),
            identity: crate::reopen::Identity {
                id: devops().id,
                ..Default::default()
            },
            from: Some(crate::reopen::HandedFrom {
                id: None,
                chat: steward().chat,
                name: steward().name,
                workspace: crate::active::Place::Workspace("alpha".to_owned()),
                report: owed,
                mode: crate::reopen::Mode::Handoff,
                depth: 1,
                root: None,
                above: None,
                by_person: false,
                long: false,
                policy: None,
            }),
            ..Default::default()
        }],
        dealt: devops().chat,
        ..Default::default()
    };
    crate::reopen::write(root, &record).unwrap();
}

#[test]
fn the_persona_chat_s_newest_session_record_is_the_one_its_dispatch_names() {
    // #1456, #1513: a report after a relaunch names the record the task wrote last.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    session_recorded(&root, &devops(), "workspaces/beta/sessions/first.md");
    session_recorded(&root, &devops(), "workspaces/beta/sessions/second.md");

    // The record names the first it wrote; the newest is kept once, in the chat's file
    // (#9641).
    let record = read(&root, &opened.id).unwrap();
    assert_eq!(
        record.worker.session_record.as_deref(),
        Some("workspaces/beta/sessions/first.md")
    );
    assert_eq!(
        worker_last_record(&root, &record).as_deref(),
        Some("workspaces/beta/sessions/second.md")
    );
    assert!(sound(&record));
}

// ----- #1556 -----

#[test]
fn names_dated_after_now_never_push_the_real_records_out_of_a_bounded_read() {
    // A writer of the store could name files far in the future: they sort first by name, and a
    // read of the newest would read them and none of the real ones.
    let (_d, root) = project();
    let mut real = Vec::new();
    for _ in 0..2 {
        real.push(open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    let later = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 365 * 50);
    for n in 0..3 {
        let ms = u64::try_from(later.as_millisecond()).unwrap() + n;
        let id = ulid::Ulid::from_parts(ms, 0).to_string();
        let record = Record {
            id: id.clone(),
            ..real[0].clone()
        };
        std::fs::write(
            dir(&root).join(format!("{id}.json")),
            serde_json::to_string_pretty(&record).unwrap(),
        )
        .unwrap();
    }

    let (read, unread) = newest(&root, 2, jiff::Timestamp::now());

    let ids: Vec<&str> = read.iter().map(|record| record.id.as_str()).collect();
    assert_eq!(ids, [real[1].id.as_str(), real[0].id.as_str()]);
    assert_eq!(unread, 3);
    // Read where there is room after the real ones.
    assert_eq!(newest(&root, 10, jiff::Timestamp::now()).0.len(), 5);
}

#[test]
fn a_task_settled_at_open_whose_asking_chat_does_not_come_back_is_cleared_and_forgotten() {
    // As one that ends after its asking chat closed is while the app runs (#1520).
    let (_d, root) = project();
    let back = ChatRef {
        chat: 4,
        id: Some("01K6ASKERBACK0000000000000".to_owned()),
        name: "steward 4".to_owned(),
        persona: Some("steward".to_owned()),
    };
    let task = |asker: ChatRef, worker: u32| Opening {
        mode: Mode::Task,
        task: Some(format!("task {worker}")),
        asker: Asker {
            chat: asker,
            ..a_handoff().asker
        },
        worker: Worker {
            chat: ChatRef {
                chat: worker,
                id: Some(mint()),
                name: format!("task {worker}"),
                persona: Some("devops".to_owned()),
            },
            ..a_handoff().worker
        },
        ..a_handoff()
    };
    let gone = open(&root, task(steward(), 7), at("2026-10-07T12:00:00Z")).unwrap();
    let kept = open(&root, task(back.clone(), 8), at("2026-10-07T12:00:00Z")).unwrap();
    for id in [&gone.id, &kept.id] {
        said(
            &root,
            id,
            crate::dispatchtalk::Kind::Note,
            "The words.",
            at("2026-10-07T12:01:00Z"),
        )
        .unwrap();
    }
    // The reopen record brings back the second task's asking chat, and neither task's chat.
    reopening(&root, 4, back.id.as_deref().unwrap());

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 2);

    let gone = read(&root, &gone.id).unwrap();
    assert!(gone.cleared, "nobody is left to see its row");
    assert!(gone.talk.iter().all(|said| said.text.is_empty()));
    assert!(gone.report.is_some(), "its report stays with the record");
    let kept = read(&root, &kept.id).unwrap();
    assert!(!kept.cleared);
    assert_eq!(kept.talk[0].text, "The words.");
}

#[test]
fn a_task_whose_asking_chat_comes_back_resumed_keeps_its_row_and_its_words() {
    // #1556: a chat brought back that resumed the asking chat is handed the task's report, so
    // the asking chat is not gone.
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            mode: Mode::Task,
            worker: Worker {
                chat: ChatRef {
                    chat: 7,
                    id: Some(mint()),
                    name: "task 7".to_owned(),
                    persona: Some("devops".to_owned()),
                },
                ..a_handoff().worker
            },
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "The words.",
        at("2026-10-07T12:01:00Z"),
    )
    .unwrap();
    // The reopen record brings back chat 4, which resumed `steward 3`.
    let record = crate::reopen::Record {
        chats: vec![crate::reopen::Chat {
            program: "claude".into(),
            number: Some(4),
            identity: crate::reopen::Identity {
                id: Some("01K6RESVMED000000000000000".to_owned()),
                resumed_from: steward().id,
                ..Default::default()
            },
            ..Default::default()
        }],
        dealt: 4,
        ..Default::default()
    };
    crate::reopen::write(&root, &record).unwrap();

    assert_eq!(settle_on_open(&root, at("2026-10-08T09:00:00Z")), 1);

    let settled = read(&root, &opened.id).unwrap();
    assert!(!settled.running());
    assert!(!settled.cleared);
    assert_eq!(settled.talk[0].text, "The words.");
}

/// #1698: a folder named by its whole path is handed to `moved` and written as it answers; a
/// folder in the project (relative) and one `moved` does not know are left as they were.
#[test]
fn a_folder_named_by_its_whole_path_follows_a_move() {
    let (_d, root) = project();
    let with = |folder: &str| {
        let mut opening = a_handoff();
        opening.place.folder = Some(folder.to_owned());
        open(&root, opening, at("2026-10-07T12:00:00Z")).unwrap().id
    };
    let old = with("/old/place/workspaces/beta");
    let elsewhere = with("/somewhere/else");
    let relative = with("workspaces/beta");

    let rewritten = folders_moved(&root, |folder| {
        folder
            .strip_prefix("/old/place")
            .ok()
            .map(|rest| rest.display().to_string())
    })
    .unwrap();

    assert_eq!(rewritten, 1);
    let folder = |id: &str| read(&root, id).unwrap().place.folder.unwrap();
    assert_eq!(folder(&old), "workspaces/beta");
    assert_eq!(folder(&elsewhere), "/somewhere/else");
    assert_eq!(folder(&relative), "workspaces/beta");
}

// ----- the record before the cut (#1472) --------------------------------------------------

/// What the app writes for a worktree task let through, before its worktree is cut: the chat
/// it will be has a number and no id yet, and no harness has started.
fn before_the_cut(piece: &str) -> Opening {
    let mut opening = a_worktree_task(piece);
    opening.mode = Mode::Task;
    opening.worker = Worker {
        chat: ChatRef {
            chat: 7,
            id: None,
            name: "check prod".to_owned(),
            persona: Some("devops".to_owned()),
        },
        harness: None,
        profile: Some("work".to_owned()),
        session_record: None,
        rest: Default::default(),
    };
    opening.place.folder = None;
    opening
}

#[test]
fn a_record_opened_before_its_worktree_is_cut_is_written_over_once_its_chat_has_started() {
    // #1472: the record is opened before the cut, so an app that quits between the two
    // leaves no worktree that no dispatch lists. Once the chat starts, its facts are written
    // over that record, under the same id; nothing else is ever written over.
    let (_d, root) = project();
    let id = mint();
    let piece = crate::dispatchplace::piece_name("check prod", &id);
    open_as(
        &root,
        id.clone(),
        before_the_cut(&piece),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    assert!(read(&root, &id).unwrap().running());

    let started = open_as(
        &root,
        id.clone(),
        a_worktree_task(&piece),
        at("2026-10-07T12:00:02Z"),
    )
    .expect("the started chat's record is written over the one before the cut");

    assert_eq!(read(&root, &id), Some(started.clone()));
    assert_eq!(started.worker.chat, devops());
    assert_eq!(list(&root).len(), 1);
    // Now it names its chat, it is written once again.
    let again = open_as(
        &root,
        id.clone(),
        a_worktree_task(&piece),
        at("2026-10-07T12:01:00Z"),
    );
    assert_eq!(
        again.expect_err("written once").kind(),
        io::ErrorKind::AlreadyExists
    );
}

#[test]
fn a_record_before_the_cut_is_withdrawn_where_the_start_fails_and_only_that_one() {
    let (_d, root) = project();
    let id = mint();
    let piece = crate::dispatchplace::piece_name("check prod", &id);
    open_as(
        &root,
        id.clone(),
        before_the_cut(&piece),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    assert!(withdraw(&root, &id).unwrap());
    assert_eq!(read(&root, &id), None);
    assert!(!withdraw(&root, &id).unwrap(), "nothing left to withdraw");

    // A record whose chat started is never withdrawn.
    let started = open(&root, a_worktree_task(&piece), at("2026-10-07T12:00:00Z")).unwrap();
    assert!(!withdraw(&root, &started.id).unwrap());
    assert!(read(&root, &started.id).is_some());
    // Nor one that did not start and was ended as such: that is its row.
    let ended = open(&root, before_the_cut(&piece), at("2026-10-07T12:00:00Z")).unwrap();
    did_not_start(
        &root,
        &ended.id,
        "no harness",
        1,
        at("2026-10-07T12:00:01Z"),
    )
    .unwrap();
    assert!(!withdraw(&root, &ended.id).unwrap());
    assert!(read(&root, &ended.id).is_some());
}

#[test]
fn a_record_before_the_cut_whose_app_quit_is_settled_as_the_project_opens() {
    // The app quit between the record and the start: no chat of a later launch is that one,
    // so it ends unreported, and its worktree is one an ended dispatch lists (which the look
    // as the project opens takes away where nothing was written in it).
    let (_d, root) = project();
    let id = mint();
    let piece = crate::dispatchplace::piece_name("check prod", &id);
    open_as(
        &root,
        id.clone(),
        before_the_cut(&piece),
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    assert_eq!(settle(&root, |_| false, at("2026-10-07T13:00:00Z")), 1);

    let settled = read(&root, &id).unwrap();
    assert!(!settled.running());
    assert_eq!(
        settled
            .place
            .worktree
            .as_ref()
            .map(|tree| tree.piece.as_str()),
        Some(piece.as_str())
    );
    // Ended, it is written once, as any other.
    let again = open_as(
        &root,
        id.clone(),
        a_worktree_task(&piece),
        at("2026-10-07T13:00:01Z"),
    );
    assert!(again.is_err());
}

#[test]
fn a_task_whose_chat_ended_with_no_window_there_ends_unreported_and_is_owed_to_its_asker() {
    // #2003: the session host settles it as its program ends, and the window, back, hands the
    // asking chat the report.
    let (_d, root) = project();
    let task = Opening {
        mode: Mode::Task,
        ..a_handoff()
    };
    let ended = open(&root, task.clone(), at("2026-10-07T12:00:00Z")).unwrap();
    let another = open(
        &root,
        Opening {
            worker: Worker {
                chat: ChatRef {
                    chat: 9,
                    id: Some("01K6W0RKER000000000000000C".to_owned()),
                    name: "devops 9".to_owned(),
                    persona: Some("devops".to_owned()),
                },
                ..task.worker.clone()
            },
            ..task
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();

    let settled = ended_unwatched(
        &root,
        devops().id.as_deref().unwrap(),
        devops().chat,
        at("2026-10-08T09:00:00Z"),
    );

    assert_eq!(settled, 1);
    let ended = read(&root, &ended.id).unwrap();
    assert_eq!(ended.ended_by, Some(EndedBy::Unreported));
    assert_eq!(
        ended.report.map(|report| (report.outcome, report.text)),
        Some((Outcome::Failed, ENDED_WITHOUT_A_REPORT.to_owned()))
    );
    assert_eq!(
        ended.undelivered,
        Some(Undelivered {
            kept: None,
            rest: Default::default(),
        })
    );
    assert!(
        read(&root, &another.id).unwrap().running(),
        "another chat's is not touched"
    );
}

#[test]
fn a_task_ended_unreported_is_owed_to_its_asker_in_the_same_write_that_ends_it() {
    // #2272: a reader of the record never finds the task ended and owed to nobody. Each
    // version of the record is read as it lands, the instant before any reader could see it.
    let (_d, root) = project();
    let task = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let landed = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = landed.clone();
    let _watching = crate::rewrite::hook::set(move |_, temp| {
        let text = std::fs::read_to_string(temp)?;
        seen.borrow_mut()
            .push(parse(&text).expect("a record lands"));
        Ok(())
    });

    let settled = ended_unwatched(
        &root,
        devops().id.as_deref().unwrap(),
        devops().chat,
        at("2026-10-08T09:00:00Z"),
    );

    assert_eq!(settled, 1);
    let landed = landed.borrow();
    assert!(
        landed
            .iter()
            .any(|record| record.id == task.id && !record.running()),
        "the task's end was written"
    );
    for record in landed.iter().filter(|record| record.id == task.id) {
        assert!(
            record.running() || record.undelivered.is_some(),
            "ended, it is owed to the chat that asked in the same write"
        );
    }
}

/// A task of [`devops`]'s that waits on its request, having reported "Built it." (#10649).
fn a_task_that_reported_and_waits(root: &Path) -> Record {
    let task = open(
        root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let ending = Ending {
        report: Some(Report {
            outcome: Outcome::Done,
            text: "Built it.".to_owned(),
            changed: Changed::default(),
            rest: Default::default(),
        }),
        usage: None,
    };
    assert!(starts_waiting(root, &task.id, 12).unwrap());
    assert!(reported_while_waiting(root, &task.id, ending, at("2026-10-07T13:00:00Z")).unwrap());
    task
}

#[test]
fn a_waiting_task_whose_program_ended_with_no_window_there_waits_on_and_is_owed_to_nobody() {
    let (_d, root) = project();
    let task = a_task_that_reported_and_waits(&root);

    let settled = ended_unwatched(
        &root,
        devops().id.as_deref().unwrap(),
        devops().chat,
        at("2026-10-08T09:00:00Z"),
    );

    assert_eq!(settled, 0);
    let kept = read(&root, &task.id).unwrap();
    assert!(kept.running());
    assert_eq!(kept.undelivered, None);
}

#[test]
fn a_waiting_task_whose_chat_is_gone_ends_with_the_report_it_sent_and_is_owed_to_nobody() {
    let (_d, root) = project();
    let task = a_task_that_reported_and_waits(&root);

    assert_eq!(settle(&root, |_| false, at("2026-10-08T09:00:00Z")), 1);

    let ended = read(&root, &task.id).unwrap();
    assert!(!ended.running());
    assert_eq!(
        ended.report.map(|report| (report.outcome, report.text)),
        Some((Outcome::Done, "Built it.".to_owned()))
    );
    assert_eq!((ended.ended_by, ended.undelivered), (None, None));
    assert!(ended.earlier.is_empty(), "moved, not copied");
}

/// What it waits on could not be written on its record, or an older build wrote it: the report it
/// sent as it began to wait says that it does.
#[test]
fn a_task_whose_record_keeps_only_the_report_it_waits_with_is_a_waiting_one() {
    let (_d, root) = project();
    let task = a_task_that_reported_and_waits(&root);
    change(&root, &task.id, |record| record.waits.take().is_some()).unwrap();
    let (id, chat) = (devops().id.unwrap(), devops().chat);
    let now = at("2026-10-08T09:00:00Z");

    assert_eq!(ended_unwatched(&root, &id, chat, now), 0);
    assert!(read(&root, &task.id).unwrap().running());

    assert_eq!(settle(&root, |_| false, now), 1);
    let ended = read(&root, &task.id).unwrap();
    let said = ended.report.map(|report| report.text);
    assert_eq!(said.as_deref(), Some("Built it."));
    assert_eq!((ended.ended_by, ended.undelivered), (None, None));
}

#[test]
fn a_chat_that_ended_with_no_window_there_and_worked_no_dispatch_settles_nothing() {
    let (_d, root) = project();
    let running = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();

    let settled = ended_unwatched(
        &root,
        "01K6NOTAWORKER00000000000D",
        7,
        at("2026-10-08T09:00:00Z"),
    );

    assert_eq!(
        settled, 0,
        "a record names its chat by its id, never its number alone"
    );
    assert!(read(&root, &running.id).unwrap().running());
}

// ----- drawn masked (#1872) ------------------------------------------------------------------

#[test]
fn a_vault_value_the_store_cut_through_is_masked_in_the_part_it_kept() {
    // A value with no shape, which only purlis's memory of it finds, standing across the cap:
    // the store keeps only its start, which no whole match finds.
    let value = format!("{}-{}-{}", "straddling", "vault words", "a83f");
    crate::secrets::seen::remember(&value);
    let start = &value[..12];
    let before = "x".repeat(MOST_BRIEF_BYTES - start.len());
    let brief = format!("{before}{value} and words after it{}", "y".repeat(400));
    let (_d, root) = project();
    let opened = open(
        &root,
        Opening {
            brief,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let record = read(&root, &opened.id).expect("it reads");
    assert!(record.brief.contains(start), "the store kept its start");

    let drawn = masked(&record.brief);
    assert!(!drawn.contains(start), "its start is not drawn");
    assert!(drawn.ends_with(&format!(" [cut at {MOST_BRIEF_BYTES} bytes]")));
    assert!(drawn.starts_with("xxxx"), "what stands before it is drawn");

    let sent = brief_sent(&record);
    assert_eq!(sent.kept, BriefKept::Cut);
    assert!(!masked_brief(&sent).contains(start));
}

#[test]
fn a_report_s_changed_words_are_masked_and_absent_ones_stay_absent() {
    let token = format!("{}{}", "ghp_", "0123456789abcdefghijABCDEFGHIJ012345");
    let mut report = done("Healthy.");
    report.changed.said = None;
    assert_eq!(report.changed_said_masked(), None);
    report.changed.said = Some(format!("Rotated {token} in values.yaml"));
    assert_eq!(
        report.changed_said_masked().as_deref(),
        Some("Rotated *** in values.yaml")
    );
}

#[test]
fn a_long_brief_drawn_again_is_drawn_the_same() {
    // Kept once masked: on a release build with three values known, about 30 ms the first
    // time and about 11 µs again (#1872). No time is asserted: another test can remember a
    // value between the two, and that rightly masks it again.
    for n in 0..3 {
        crate::secrets::seen::remember(&format!("drawn again value {n} {}", "z".repeat(10 * n)));
    }
    // Characters no test remembers as a value, so nothing in it is masked.
    let brief = "ǂ ".repeat(MOST_BRIEF_BYTES / 4);
    let drawn = masked(&brief);
    assert_eq!(drawn, brief, "nothing in it is a secret");
    assert_eq!(masked(&brief), drawn);
}

#[test]
fn a_task_s_last_note_is_dated_on_its_record_whether_or_not_its_words_are_kept() {
    // #3900: after a restart, a task with notes on its record is not said to be unheard from.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    assert_eq!(read(&root, &opened.id).unwrap().last_note, None);

    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "halfway",
        at("2026-10-07T12:10:00Z"),
    )
    .unwrap();
    // A question is no note.
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Question,
        "which cluster?",
        at("2026-10-07T12:20:00Z"),
    )
    .unwrap();
    assert_eq!(
        read(&root, &opened.id).unwrap().last_note.as_deref(),
        Some("2026-10-07T12:10:00+00:00")
    );
    // Past what a record keeps the words of, the date still moves.
    let long = "x".repeat(MOST_SAID_BYTES);
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        &long,
        at("2026-10-07T12:30:00Z"),
    )
    .unwrap();
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "later",
        at("2026-10-07T12:40:00Z"),
    )
    .unwrap();
    assert_eq!(
        read(&root, &opened.id).unwrap().last_note.as_deref(),
        Some("2026-10-07T12:40:00+00:00")
    );
}

#[test]
fn a_task_s_last_note_reads_from_its_record_with_its_words_where_they_were_kept() {
    // #3956: what a long-running task's list row says after a restart, from its record.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    assert_eq!(last_note_of(&read(&root, &opened.id).unwrap()), None);

    let note = |text: &str, when: &str| {
        said(
            &root,
            &opened.id,
            crate::dispatchtalk::Kind::Note,
            text,
            at(when),
        )
        .unwrap();
    };
    note("first pass done", "2026-10-07T12:05:00Z");
    note("halfway", "2026-10-07T12:10:00Z");
    // A question after it is no note: the note before it is still the last.
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Question,
        "which cluster?",
        at("2026-10-07T12:20:00Z"),
    )
    .unwrap();
    assert_eq!(
        last_note_of(&read(&root, &opened.id).unwrap()),
        Some(LastNote {
            at: at("2026-10-07T12:10:00Z"),
            text: Some("halfway".to_owned()),
        })
    );

    // A newer note whose words the record did not keep (past what it keeps): the time is
    // still read, and the older note's words are never taken for the newer one's.
    let mut record = read(&root, &opened.id).unwrap();
    record.last_note = Some("2026-10-07T12:40:00+00:00".to_owned());
    assert_eq!(
        last_note_of(&record),
        Some(LastNote {
            at: at("2026-10-07T12:40:00Z"),
            text: None,
        })
    );
    // Words expired since its dispatch ended are no words.
    let mut expired = read(&root, &opened.id).unwrap();
    for said in &mut expired.talk {
        said.text.clear();
    }
    assert_eq!(
        last_note_of(&expired),
        Some(LastNote {
            at: at("2026-10-07T12:10:00Z"),
            text: None,
        })
    );
}

#[test]
fn a_newer_note_past_what_the_record_keeps_never_reads_with_an_older_note_s_words() {
    // #3956: stamps are whole seconds, and a note past the caps is counted, not kept: the
    // last note kept, of the same second, is not the last one sent.
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let note = |text: &str| {
        said(
            &root,
            &opened.id,
            crate::dispatchtalk::Kind::Note,
            text,
            at("2026-10-07T12:10:00Z"),
        )
        .unwrap()
    };
    note("halfway");
    let filler = "x".repeat(MOST_MESSAGE_BYTES);
    while matches!(note(&filler), Taken::Kept(_)) {}
    note("later");
    let record = read(&root, &opened.id).unwrap();
    assert!(
        usize::try_from(record.messages).unwrap() > record.talk.len(),
        "notes were counted and not kept"
    );

    assert_eq!(
        last_note_of(&record),
        Some(LastNote {
            at: at("2026-10-07T12:10:00Z"),
            text: None,
        })
    );
}

#[test]
fn a_note_whose_words_were_left_out_as_a_secret_reads_with_no_words() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        &format!("token {}{}", "ghp_", "0123456789abcdefghijABCDEFGHIJ012345"),
        at("2026-10-07T12:10:00Z"),
    )
    .unwrap();
    let record = read(&root, &opened.id).unwrap();
    assert!(
        record.talk.last().unwrap().left_out,
        "the words are not kept"
    );
    assert_eq!(
        last_note_of(&record),
        Some(LastNote {
            at: at("2026-10-07T12:10:00Z"),
            text: None,
        })
    );
}

/// A moment well after the store's folder last changed: a look then is trusted.
fn settled(root: &Path) -> std::time::SystemTime {
    std::fs::metadata(dir(root)).unwrap().modified().unwrap() + A_FOLDER_TIME_SETTLES
}

/// The ids of the steward's tasks `running` names orphaned, nothing here being their chat.
fn orphans(running: &mut Running, root: &Path, now: std::time::SystemTime) -> Vec<String> {
    running
        .orphaned_at(root, now, &steward(), |_| false)
        .into_iter()
        .map(|one| one.id.clone())
        .collect()
}

#[test]
fn the_running_records_are_read_once_and_again_only_after_the_store_changed() {
    // #3932: the per-turn roster names orphans from the records without a read every turn.
    let (_d, root) = project();
    let mut running = Running::default();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let later = settled(&root);
    assert_eq!(orphans(&mut running, &root, later), vec![opened.id.clone()]);

    // A file changed behind the store's back, in place, is not looked at: nothing reads the
    // store again until it has changed.
    let path = dir(&root).join(format!("{}.json", opened.id));
    let kept = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, "not a record").unwrap();
    assert_eq!(orphans(&mut running, &root, later), vec![opened.id.clone()]);
    std::fs::write(&path, kept).unwrap();

    // Its end, written through the store, is read at once.
    let ending = Ending {
        report: Some(done("healthy")),
        usage: None,
    };
    assert!(close(&root, &opened.id, ending, at("2026-10-07T12:01:00Z")).unwrap());
    assert!(
        orphans(&mut running, &root, settled(&root)).is_empty(),
        "it has ended"
    );
}

#[cfg(unix)]
#[test]
fn a_look_taken_while_the_folder_s_time_is_fresh_is_read_again_at_the_next() {
    // #3932, git's racy rule: another process can rename a record in within the same tick of
    // the folder's clock as a look, which then sees no change. A look that recent is not
    // trusted, so the next one reads again.
    let (_d, root) = project();
    let first = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let mut running = Running::default();
    let fresh = std::fs::metadata(dir(&root)).unwrap().modified().unwrap();
    assert_eq!(orphans(&mut running, &root, fresh).len(), 1);

    // Another process's record, put in place without moving anything this look could see:
    // the folder's time set back to what it was, as a write in the same tick leaves it.
    let copy = read(&root, &first.id).unwrap();
    let id = mint();
    let text = serde_json::to_string(&Record {
        id: id.clone(),
        ..copy
    })
    .unwrap();
    let temp = dir(&root).join("elsewhere.tmp");
    std::fs::write(&temp, text).unwrap();
    std::fs::rename(&temp, dir(&root).join(format!("{id}.json"))).unwrap();
    std::fs::File::open(dir(&root))
        .unwrap()
        .set_modified(fresh)
        .unwrap();

    assert_eq!(orphans(&mut running, &root, fresh).len(), 2);
}

#[cfg(unix)]
#[test]
fn a_record_written_by_another_process_is_read_once_the_store_s_folder_changed() {
    let (_d, root) = project();
    let first = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let mut running = Running::default();
    assert_eq!(orphans(&mut running, &root, settled(&root)).len(), 1);

    // Another process's write is a new file renamed in, which changes the folder; set to a
    // time apart from the last look's, whatever the file system's clock.
    let copy = read(&root, &first.id).unwrap();
    let id = mint();
    let text = serde_json::to_string(&Record {
        id: id.clone(),
        ..copy
    })
    .unwrap();
    let temp = dir(&root).join("elsewhere.tmp");
    std::fs::write(&temp, text).unwrap();
    std::fs::rename(&temp, dir(&root).join(format!("{id}.json"))).unwrap();
    let moved = settled(&root) + A_FOLDER_TIME_SETTLES;
    std::fs::File::open(dir(&root))
        .unwrap()
        .set_modified(moved)
        .unwrap();

    assert_eq!(
        orphans(&mut running, &root, moved + A_FOLDER_TIME_SETTLES).len(),
        2
    );
}

#[test]
fn the_running_records_are_kept_without_their_brief_or_talk_and_an_ended_one_is_not_read_again() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "halfway",
        at("2026-10-07T12:10:00Z"),
    )
    .unwrap();
    let ended = open(&root, a_handoff(), at("2026-10-07T12:00:01Z")).unwrap();
    let ending = Ending {
        report: Some(done("healthy")),
        usage: None,
    };
    assert!(close(&root, &ended.id, ending, at("2026-10-07T12:01:00Z")).unwrap());

    let mut running = Running::default();
    let kept: Vec<Record> = running
        .orphaned_at(&root, settled(&root), &steward(), |_| false)
        .into_iter()
        .cloned()
        .collect();
    assert_eq!(kept.len(), 1);
    assert!(kept[0].brief.is_empty() && kept[0].talk.is_empty(), "slim");
    assert_eq!(kept[0].task.as_deref(), Some("check prod"));

    // The ended record is not read again: were it, this copy of it, running, would be named.
    let path = dir(&root).join(format!("{}.json", ended.id));
    let mut back = read(&root, &ended.id).unwrap();
    back.ended = None;
    std::fs::write(&path, serde_json::to_string(&back).unwrap()).unwrap();
    // A change to the store, through it, so the next look reads.
    said(
        &root,
        &opened.id,
        crate::dispatchtalk::Kind::Note,
        "later",
        at("2026-10-07T12:20:00Z"),
    )
    .unwrap();
    assert_eq!(
        orphans(&mut running, &root, settled(&root)),
        vec![opened.id]
    );
}

#[test]
fn a_running_task_is_orphaned_where_nothing_here_is_its_chat() {
    let (_d, root) = project();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let mut running = Running::default();
    let now = settled(&root);

    let mut orphans = |here: &dyn Fn(&ChatRef) -> bool, asker: &ChatRef| -> Vec<String> {
        running
            .orphaned_at(&root, now, asker, here)
            .into_iter()
            .map(|one| one.id.clone())
            .collect()
    };
    // Its chat is open, coming back, or waiting to start again: no orphan.
    assert!(orphans(&|chat| chat.id == devops().id, &steward()).is_empty());
    // Nothing here is it: the steward's orphan, and nobody else's.
    assert_eq!(orphans(&|_| false, &steward()), vec![opened.id]);
    assert!(orphans(&|_| false, &devops()).is_empty());
    // An asking chat known by number alone has no orphans: a number is dealt again.
    let by_number = ChatRef {
        id: None,
        ..steward()
    };
    assert!(orphans(&|_| false, &by_number).is_empty());
}

#[test]
fn a_question_with_no_answer_after_it_is_what_counts_as_asked_and_unanswered() {
    let talk = |kinds: &[&str]| -> Vec<Said> {
        kinds
            .iter()
            .map(|kind| {
                serde_json::from_value(serde_json::json!({
                    "at": "2026-11-02T00:00:00Z",
                    "kind": kind,
                    "text": "",
                }))
                .expect("a message")
            })
            .collect()
    };
    assert!(!asked_and_unanswered(&talk(&[])));
    assert!(!asked_and_unanswered(&talk(&["note"])));
    assert!(asked_and_unanswered(&talk(&["question"])));
    assert!(asked_and_unanswered(&talk(&["question", "note"])));
    assert!(!asked_and_unanswered(&talk(&[
        "question", "answer", "note"
    ])));
    assert!(asked_and_unanswered(&talk(&[
        "question", "answer", "question"
    ])));
}

#[test]
fn the_drawn_records_are_read_again_only_after_the_store_changed() {
    // #6235: a page's chats feed is asked again at each move of a board, and reads the
    // records only when they have changed.
    let (_d, root) = project();
    let mut drawing = Drawing::default();
    let opened = open(&root, a_handoff(), at("2026-10-07T12:00:00Z")).unwrap();
    let later = settled(&root);
    let ids = |drawing: &mut Drawing, now| -> Vec<(String, bool)> {
        drawing
            .drawn_at(&root, now)
            .records
            .iter()
            .map(|r| (r.id.clone(), r.running()))
            .collect()
    };
    assert_eq!(ids(&mut drawing, later), [(opened.id.clone(), true)]);
    assert!(
        drawing.drawn_at(&root, later).records[0].brief.is_empty(),
        "kept without its brief"
    );

    // A file changed behind the store's back, in place, is not read again.
    let path = dir(&root).join(format!("{}.json", opened.id));
    let kept = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, "not a record").unwrap();
    assert_eq!(ids(&mut drawing, later), [(opened.id.clone(), true)]);
    std::fs::write(&path, kept).unwrap();

    // Its end, written through the store, is read at once.
    let ending = Ending {
        report: Some(done("healthy")),
        usage: None,
    };
    assert!(close(&root, &opened.id, ending, at("2026-10-07T12:01:00Z")).unwrap());
    assert_eq!(ids(&mut drawing, settled(&root)), [(opened.id, false)]);
}

#[test]
fn a_drawing_hands_history_a_task_once_it_ended_after_it_was_drawn_running() {
    // #6235's review: a `purlis.chats` page drew the task while it ran, which history leaves
    // out, and its end through the store makes it a row of history at the next look.
    let (_d, root) = project();
    let mut drawing = Drawing::default();
    let task = open(
        &root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-10-07T12:00:00Z"),
    )
    .unwrap();
    let asked = crate::catalogue::chats::Asked {
        history: true,
        limit: crate::catalogue::chats::HISTORY_DEFAULT,
    };
    let listed = |drawing: &mut Drawing, now| -> Vec<(String, String)> {
        let records = &drawing.drawn_at(&root, now).records;
        crate::catalogue::chats::answer(&root, &[], records, "beta", asked)["chats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["id"].as_str().unwrap().to_owned(),
                    c["state"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    assert_eq!(
        listed(&mut drawing, settled(&root)),
        [],
        "a running task is no history"
    );
    let ending = Ending {
        report: Some(done("healthy")),
        usage: None,
    };
    assert!(close(&root, &task.id, ending, at("2026-10-07T12:01:00Z")).unwrap());
    assert_eq!(
        listed(&mut drawing, settled(&root)),
        [(devops().id.unwrap(), "ended".to_owned())]
    );
}

const PARENT: &str = "01K6ASKER0000000000000000A";
const CHILD: &str = "01K6W0RKER000000000000000B";
const GRANDCHILD: &str = "01K6SUBTASK00000000000000C";
const CUT: &str = "task/work-1";

fn builder(id: &str) -> ChatRef {
    ChatRef {
        persona: Some("builder".to_owned()),
        ..chat_of(id)
    }
}

fn chat_of(id: &str) -> ChatRef {
    ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: "a chat".to_owned(),
        persona: None,
    }
}

/// A task of `PARENT` to `CHILD` as lineage reads it: the same workspace and persona, a branch
/// purlis cut. Each test breaks one condition.
fn a_task_as_lineage_wants_it() -> Opening {
    let mut opening = a_handoff();
    opening.mode = Mode::Task;
    opening.persona = Some("builder".to_owned());
    opening.asker = Asker {
        chat: builder(PARENT),
        workspace: Some("alpha".to_owned()),
        ..Asker::default()
    };
    opening.worker.chat = builder(CHILD);
    opening.place = Place {
        workspace: Some("alpha".to_owned()),
        folder: None,
        worktree: Some(Worktree {
            repo: "app".to_owned(),
            piece: "work-1".to_owned(),
            branch: Some(CUT.to_owned()),
            there_before: false,
            removed: None,
            kept: Vec::new(),
            rest: Default::default(),
        }),
        rest: Default::default(),
    };
    opening
}

fn end_it(root: &Path, record: &Record) {
    assert!(
        close(
            root,
            &record.id,
            Ending::default(),
            at("2026-11-24T10:00:00Z")
        )
        .unwrap()
    );
}

/// Whether `PARENT` may take up `branch` of `CHILD` under the records of `root`.
fn lineage(root: &Path, branch: &str) -> bool {
    ended_child_branch(&list(root), PARENT, CHILD, branch)
}

fn an_ended_task(root: &Path, change: impl FnOnce(&mut Opening)) {
    let mut opening = a_task_as_lineage_wants_it();
    change(&mut opening);
    let record = open(root, opening, at("2026-11-24T09:00:00Z")).unwrap();
    end_it(root, &record);
}

#[test]
fn a_parent_may_take_up_the_cut_branch_of_its_ended_direct_child() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    assert!(lineage(&root, CUT));
}

#[test]
fn a_running_child_is_no_lineage() {
    let (_d, root) = project();
    open(
        &root,
        a_task_as_lineage_wants_it(),
        at("2026-11-24T09:00:00Z"),
    )
    .unwrap();
    assert!(!lineage(&root, CUT));
}

#[test]
fn a_child_still_running_on_a_second_task_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    open(
        &root,
        a_task_as_lineage_wants_it(),
        at("2026-11-24T11:00:00Z"),
    )
    .unwrap();
    assert!(!lineage(&root, CUT));
}

#[test]
fn a_grandchild_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    // GRANDCHILD was asked for by CHILD, which PARENT asked for.
    let mut opening = a_task_as_lineage_wants_it();
    opening.asker.chat = builder(CHILD);
    opening.worker.chat = builder(GRANDCHILD);
    let record = open(&root, opening, at("2026-11-24T09:30:00Z")).unwrap();
    end_it(&root, &record);
    assert!(!ended_child_branch(&list(&root), PARENT, GRANDCHILD, CUT));
    assert!(ended_child_branch(&list(&root), CHILD, GRANDCHILD, CUT));
}

#[test]
fn another_persona_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |o| {
        o.persona = Some("tester".to_owned());
        o.worker.chat.persona = Some("tester".to_owned());
    });
    assert!(!lineage(&root, CUT));
}

#[test]
fn a_task_of_no_named_persona_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |o| {
        o.persona = None;
        o.asker.chat.persona = None;
    });
    assert!(!lineage(&root, CUT));
}

#[test]
fn another_workspace_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |o| o.place.workspace = Some("beta".to_owned()));
    assert!(!lineage(&root, CUT));
}

#[test]
fn a_branch_other_than_the_cut_one_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    assert!(!lineage(&root, "task/other"));
    assert!(!lineage(&root, "TASK/WORK-1"), "the name is exact");
    assert!(!lineage(&root, ""));
}

#[test]
fn a_task_with_no_cut_branch_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |o| o.place.worktree = None);
    assert!(!lineage(&root, CUT));
    assert!(!lineage(&root, ""));
}

#[test]
fn a_handoff_is_no_lineage_because_the_work_moved() {
    let (_d, root) = project();
    an_ended_task(&root, |o| o.mode = Mode::Handoff);
    assert!(!lineage(&root, CUT));
}

#[test]
fn another_chat_than_the_asker_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    assert!(!ended_child_branch(
        &list(&root),
        "01K6UNRELATED0000000000000D",
        CHILD,
        CUT
    ));
    // One way: a task is not the parent of the chat that asked for it.
    assert!(!ended_child_branch(&list(&root), CHILD, PARENT, CUT));
    assert!(!ended_child_branch(&[], PARENT, CHILD, CUT));
}

#[test]
fn a_denied_allowance_is_no_lineage_whatever_the_records_say() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    let records = list(&root);
    for (allowed, on) in [(false, false), (true, true)] {
        assert_eq!(
            lineage_allows_under(allowed, &records, &[], PARENT, CHILD, CUT),
            on,
            "{allowed}"
        );
    }
}

/// The person's ruling of 2026-12-25 (#9745): a running task's branch is its direct parent's to
/// merge, by the link an ended one's is taken up by, and no other.
#[test]
fn a_running_task_is_its_direct_parents_to_merge_and_never_to_take_up() {
    let (_d, root) = project();
    let task = open(
        &root,
        a_task_as_lineage_wants_it(),
        at("2026-11-24T09:00:00Z"),
    )
    .unwrap();
    let records = list(&root);
    assert!(running_child_branch(&records, PARENT, CHILD, CUT));
    assert!(!ended_child_branch(&records, PARENT, CHILD, CUT));
    assert!(!running_child_branch(&records, CHILD, PARENT, CUT));
    assert!(!running_child_branch(&records, PARENT, CHILD, "task/other"));
    // Only while lineage is allowed, and where no torn record names the child.
    let torn = [("01K6TORN".to_owned(), format!("{{\"id\":\"{CHILD}"))];
    let other = [("01K6TORN".to_owned(), WORKED_BY_ANOTHER.to_owned())];
    let nameless = [("01K6TORN".to_owned(), "{\"v\":".to_owned())];
    let under = |allowed, unread: &[(String, String)]| {
        lineage_merges_under(allowed, &records, unread, PARENT, CHILD, CUT)
    };
    assert!(under(true, &[]));
    assert!(under(true, &other));
    assert!(!under(false, &[]));
    assert!(!under(true, &torn));
    assert!(!under(true, &nameless), "it may name the child");
    let changed = |change: &dyn Fn(&mut Record)| {
        let mut record = records[0].clone();
        change(&mut record);
        running_child_branch(&[records[0].clone(), record], PARENT, CHILD, CUT)
    };
    assert!(changed(&|_| {}));
    // One record of the child that does not read as the app's own: no link at all.
    assert!(!changed(
        &|r| r.worker.chat.name = "a\u{202e}chat".to_owned()
    ));
    let alone = |change: &dyn Fn(&mut Record)| {
        let mut record = records[0].clone();
        change(&mut record);
        running_child_branch(&[record], PARENT, CHILD, CUT)
    };
    assert!(!alone(&|r| r.mode = Mode::Handoff));
    assert!(!alone(&|r| r.place.workspace = Some("beta".to_owned())));
    assert!(!alone(&|r| r.persona = Some("tester".to_owned())));
    end_it(&root, &task);
    assert!(!running_child_branch(&list(&root), PARENT, CHILD, CUT));
}

#[test]
fn a_running_handoff_of_the_child_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    let mut opening = a_task_as_lineage_wants_it();
    opening.mode = Mode::Handoff;
    open(&root, opening, at("2026-11-24T11:00:00Z")).unwrap();
    assert!(!lineage(&root, CUT));
}

#[test]
fn an_ended_record_of_the_child_that_does_not_read_as_the_apps_own_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    let records = list(&root);
    assert!(ended_child_branch(&records, PARENT, CHILD, CUT));
    let mut unsound = records[0].clone();
    unsound.worker.chat.name = "a\u{202e}chat".to_owned();
    assert!(!sound(&unsound));
    assert!(!ended_child_branch(&[unsound], PARENT, CHILD, CUT));
}

#[test]
fn a_torn_record_that_names_the_child_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |_| {});
    let records = list(&root);
    assert!(lineage_allows_under(
        true,
        &records,
        &[],
        PARENT,
        CHILD,
        CUT
    ));
    // A write cut short inside the record of a second, running task of the child.
    let torn = vec![(
        "01K6TORN000000000000000000".to_owned(),
        format!("{{\"v\":1,\"worker\":{{\"chat\":{{\"id\":\"{CHILD}"),
    )];
    assert!(!lineage_allows_under(
        true, &records, &torn, PARENT, CHILD, CUT
    ));
    // One that names someone else leaves the child's lineage as it was.
    let other = vec![(
        "01K6TORN000000000000000001".to_owned(),
        WORKED_BY_ANOTHER.to_owned(),
    )];
    assert!(lineage_allows_under(
        true, &records, &other, PARENT, CHILD, CUT
    ));
    // One cut short before it says whom it names may name the child.
    let nameless = vec![("01K6TORN2".to_owned(), "{\"v\":".to_owned())];
    assert!(!lineage_allows_under(
        true, &records, &nameless, PARENT, CHILD, CUT
    ));
}

/// A record cut short after it says it was worked by a chat no test here names.
const WORKED_BY_ANOTHER: &str = r#"{"v":1,"worker":{"id":"01K6AB0VE00000000000000077"},"task":"#;

#[test]
fn a_task_with_no_workspace_on_either_side_is_no_lineage() {
    let (_d, root) = project();
    an_ended_task(&root, |o| {
        o.asker.workspace = None;
        o.place.workspace = None;
    });
    assert!(!lineage(&root, CUT));
}

/// **Where a task runs is kept from its start, through a move, and stands where its end could not
/// say** (#9798): a launch that can't start it again knows only what the record says.
#[test]
fn where_a_task_runs_is_kept_from_its_start() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let pool = |name: &str| StartChoice::Pool(name.to_owned());
    let now = at("2026-12-18T09:00:00Z");
    let opened = open_on(root, mint(), a_handoff(), Some(&pool("builds")), true, now).unwrap();
    assert!(read(root, &opened.id).unwrap().from_a_phone);
    let ran = || read(root, &opened.id).unwrap().where_it_ran();
    assert_eq!(ran(), Some(pool("builds")));

    assert!(now_runs_on(root, &opened.id, &StartChoice::ThisMachine).unwrap());
    assert!(!now_runs_on(root, &opened.id, &StartChoice::ThisMachine).unwrap());
    assert!(now_runs_on(root, &opened.id, &pool("tests")).unwrap());

    let ending = Ending {
        report: None,
        usage: None,
    };
    assert!(close(root, &opened.id, ending, now).unwrap());
    assert!(!now_runs_on(root, &opened.id, &pool("builds")).unwrap());
    assert!(ended_in(root, &opened.id, "conv-1", None).unwrap());
    assert_eq!(ran(), Some(pool("tests")));
}

// ----- a task waiting on its request ----------------------------------------------------

#[test]
fn a_waiting_tasks_record_has_not_ended_so_its_head_is_a_running_tasks() {
    use waiting_fixture::{ASKER, BRANCH, TASK, waiting_task_fixture};
    let (_d, root) = project();
    let task = waiting_task_fixture(&root);
    assert!(task.record.running());
    assert!(task.from.report.reported());
    let records = list(&root);
    // Its asking chat may merge its head, and never takes it up.
    assert!(running_child_branch(&records, ASKER, TASK, BRANCH));
    assert!(!ended_child_branch(&records, ASKER, TASK, BRANCH));
}

#[test]
fn a_task_whose_record_has_not_ended_has_not_finished_whatever_report_it_keeps() {
    let (_d, root) = project();
    let mut record = waiting_fixture::waiting_task_fixture(&root).record;
    record.report = Some(done("The request is open."));
    assert_eq!(Finished::of(&record), None);
    record.ended = Some("2026-12-26T10:00:00+00:00".to_owned());
    assert_eq!(Finished::of(&record), Some(Finished::Done));
}

#[test]
fn a_waiting_tasks_later_reports_are_kept_on_its_open_record_where_they_were_sent() {
    let (_d, root) = project();
    let id = waiting_fixture::waiting_task_fixture(&root).record.id;
    let tell = |text: &str, when: &str| {
        said_by(
            &root,
            &id,
            crate::dispatchtalk::Kind::FollowUp,
            None,
            text,
            at(when),
        )
        .unwrap();
    };
    let report = |text: &str, when: &str| {
        let ending = Ending {
            report: Some(done(text)),
            usage: None,
        };
        reported_while_waiting(&root, &id, ending, at(when)).unwrap()
    };
    tell("The build is red.", "2026-12-27T12:00:00Z");
    assert!(report("Fixed.", "2026-12-27T12:30:00Z"), "it is kept");
    tell("One more.", "2026-12-27T13:00:00Z");

    let record = read(&root, &id).unwrap();
    assert!(record.running(), "a report ends no wait");
    assert_eq!(record.report, None);
    assert_eq!(
        record.earlier,
        [Earlier {
            at: "2026-12-27T12:30:00+00:00".to_owned(),
            report: done("Fixed."),
            rest: Default::default(),
        }]
    );
    assert!(sound(&record));
    let lines = crate::activity::lines_of(&record, 1);
    assert_eq!(
        lines[1..]
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        ["The build is red.", "Fixed.", "One more."]
    );
    // The newest eight are kept.
    for n in 0..9 {
        assert!(report(&format!("Fix {n}."), "2026-12-27T14:00:00Z"));
    }
    let earlier = read(&root, &id).unwrap().earlier;
    assert_eq!(earlier.len(), 8);
    assert_eq!(earlier[0].report.text, "Fix 1.");
}

#[test]
fn a_record_that_has_ended_keeps_no_report_of_a_wait() {
    let (_d, root) = project();
    let id = waiting_fixture::waiting_task_fixture(&root).record.id;
    let ending = |text: &str| Ending {
        report: Some(done(text)),
        usage: None,
    };
    let kept = |text: &str, when: &str| {
        reported_while_waiting(&root, &id, ending(text), at(when)).unwrap()
    };
    assert!(kept("One.", "2026-12-27T12:00:00Z"));
    assert!(close(&root, &id, ending("Two."), at("2026-12-27T12:01:00Z")).unwrap());
    assert!(!kept("Three.", "2026-12-27T12:02:00Z"));
    assert_eq!(read(&root, &id).unwrap().earlier.len(), 1);
}

/// #10650: the end of its wait ends a task's record with the last report it kept, once, and
/// says nothing there of how its request ended.
#[test]
fn a_waiting_tasks_record_ends_with_its_last_report_once_its_wait_is_over() {
    let (_dir, root) = project();
    let id = waiting_fixture::waiting_task_fixture(&root).record.id;
    for (text, when) in [
        ("Built.", "2026-12-27T12:00:00Z"),
        ("Fixed.", "2026-12-27T13:00:00Z"),
    ] {
        let ending = Ending {
            report: Some(done(text)),
            usage: None,
        };
        assert!(reported_while_waiting(&root, &id, ending, at(when)).unwrap());
    }

    let over = || wait_over(&root, &id, "It merged.", None, at("2026-12-27T14:00:00Z")).unwrap();
    assert!(over());
    assert!(!over(), "it ends once");

    let record = read(&root, &id).unwrap();
    assert_eq!(record.ended.as_deref(), Some("2026-12-27T14:00:00+00:00"));
    assert_eq!(record.report, Some(done("Fixed.")));
    assert_eq!(record.ended_by, None);
    assert_eq!(record.earlier.len(), 1, "the last one is not kept twice");
    assert_eq!(record.earlier[0].report, done("Built."));
    assert!(sound(&record));
}

#[test]
fn a_waiting_tasks_record_with_no_report_kept_ends_with_purliss_words() {
    let (_dir, root) = project();
    let id = waiting_fixture::waiting_task_fixture(&root).record.id;
    let now = at("2026-12-27T14:00:00Z");
    assert!(wait_over(&root, &id, "It merged.", None, now).unwrap());
    let report = read(&root, &id).unwrap().report.unwrap();
    assert_eq!(
        (report.outcome, &*report.text),
        (Outcome::Done, "It merged.")
    );
}

#[test]
fn a_record_keeps_every_field_a_newer_build_put_in_it_through_this_builds_write() {
    let (_dir, root) = project();
    let mut opening = a_handoff();
    opening.mode = Mode::Task;
    opening.place.worktree = Some(Worktree {
        repo: "app".to_owned(),
        piece: "fix".to_owned(),
        branch: Some("fix/rollout".to_owned()),
        there_before: false,
        removed: None,
        kept: Vec::new(),
        rest: Default::default(),
    });
    let opened = open(&root, opening, at("2026-12-26T12:00:00Z")).unwrap();
    let ending = Ending {
        report: Some(done("It is healthy.")),
        usage: None,
    };
    assert!(close(&root, &opened.id, ending, at("2026-12-26T12:01:00Z")).unwrap());
    let file = path_of(&root, &opened.id).unwrap();
    let stored = || {
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap()
    };
    let mut whole = stored();
    whole["usage"] = serde_json::json!({"input_tokens": 1});
    whole["limit"] = serde_json::json!({"kind": "above", "limit": 30});
    whole["undelivered"] = serde_json::json!({});
    whole["earlier"] =
        serde_json::json!([{"at": "2026-12-26T12:00:30Z", "report": whole["report"]}]);
    whole["talk"] =
        serde_json::json!([{"at": "2026-12-26T12:00:20Z", "kind": "note", "text": "half"}]);
    let mut newer = crate::unknownkeys::as_a_newer_build_writes(&whole, &[]);
    std::fs::write(&file, newer.to_string()).unwrap();

    let cost = serde_json::from_value(serde_json::json!({"input_tokens": 12})).unwrap();
    assert!(usage_settled(&root, &opened.id, cost).unwrap());

    newer["usage"]["input_tokens"] = 12.into();
    assert_eq!(stored(), newer);

    let kept = format!("workspace-qa/{}-{}.json", "1".repeat(24), "a".repeat(32));
    assert!(kept_undelivered_again(&root, &opened.id, Some(&kept)).unwrap());

    newer["undelivered"]["kept"] = kept.into();
    assert_eq!(stored(), newer);
}

/// #10641's own rewrite of a record that is still open.
#[test]
fn a_waiting_tasks_report_keeps_every_field_a_newer_build_put_in_its_record() {
    let (_d, root) = project();
    let id = waiting_fixture::waiting_task_fixture(&root).record.id;
    let report = |text: &str, when: &str| {
        let ending = Ending {
            report: Some(done(text)),
            usage: None,
        };
        assert!(reported_while_waiting(&root, &id, ending, at(when)).unwrap());
    };
    report("Fixed.", "2026-12-27T12:00:00Z");
    let file = path_of(&root, &id).unwrap();
    let stored = || {
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap()
    };
    let newer = crate::unknownkeys::as_a_newer_build_writes(&stored(), &[]);
    std::fs::write(&file, newer.to_string()).unwrap();

    report("Fixed again.", "2026-12-27T13:00:00Z");

    let mut now = stored();
    let added = now["earlier"].as_array_mut().unwrap().pop().unwrap();
    assert_eq!(added["report"]["text"], "Fixed again.");
    assert_eq!(now, newer);
}

#[test]
fn a_report_ends_a_record_naming_the_branch_purlis_cut_and_never_one_the_report_names() {
    let (_dir, root) = project();
    let mut opening = a_handoff();
    opening.place.worktree = Some(Worktree {
        repo: "app".to_owned(),
        piece: "check-prod".to_owned(),
        branch: Some("check-prod".to_owned()),
        there_before: false,
        removed: None,
        kept: Vec::new(),
        rest: Default::default(),
    });
    let record = open(&root, opening, at("2026-10-01T10:00:00Z")).unwrap();

    let cost = Usage {
        input_tokens: Some(1_200),
        ..Usage::default()
    };

    let ending = ended_reporting(
        &record,
        Outcome::Blocked,
        "no access",
        Some("pushed to branch main"),
        Some(cost),
    );

    let report = ending.report.unwrap();
    assert_eq!(report.outcome, Outcome::Blocked);
    assert_eq!(report.text, "no access");
    assert_eq!(
        report.changed.said.as_deref(),
        Some("pushed to branch main")
    );
    assert_eq!(report.changed.branch.as_deref(), Some("check-prod"));
    assert_eq!(ending.usage, Some(cost));
}

/// #10983's review: a report settled in the project's home answers the fix, so a launch does not
/// tell the task to carry on with it.
#[test]
fn a_fix_reported_with_no_window_there_is_owed_no_more() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let id = waiting_fixture::waiting_task_fixture(root).record.id;
    let follow_up = crate::dispatchtalk::Kind::FollowUp;
    let sent = at("2026-12-27T12:00:00Z");
    said_by(root, &id, follow_up, None, "The build is red.", sent).unwrap();
    let owes_the_fix = || read(root, &id).unwrap().waits.unwrap().fix_owed;
    assert!(owes_the_fix(), "precondition");

    let settling = AtHome {
        lands: crate::taskreport::Lands::WhileItWaits,
        ending: Ending {
            report: Some(done("Fixed.")),
            usage: None,
        },
        owes: waiting_fixture::WAITING,
        undelivered: None,
        unread: false,
        by: None,
        way: None,
    };
    assert!(settled_at_home(root, &id, settling, at("2026-12-27T12:30:00Z")).unwrap());

    assert!(!owes_the_fix());
    assert!(read(root, &id).unwrap().running());
}

#[test]
fn a_task_cancelled_before_its_start_has_a_record_that_ended_cancelled() {
    // #8208: cancelled while it waited for disk, so its asking chat never waits on it.
    let (_d, root) = project();
    let id = mint();

    cancelled_before_its_start(
        &root,
        id.clone(),
        opened_before_the_cut(),
        "The chat that dispatched it cancelled it.",
        jiff::Timestamp::now(),
    )
    .expect("written");

    let record = read(&root, &id).expect("its record");
    assert!(!record.running() && record.did_not_start);
    assert_eq!(Finished::of(&record), Some(Finished::Cancelled));
    assert_eq!(
        record.report.map(|report| (report.outcome, report.text)),
        Some((
            Outcome::Cancelled,
            "The chat that dispatched it cancelled it.".to_owned()
        ))
    );
    assert!(running(&root).is_empty(), "nothing is left to settle");
}

/// A task's record that ended with a report that came out as `outcome`.
fn a_task_that_reported(root: &Path, outcome: Outcome, by: Option<EndedBy>) -> String {
    let task = open(
        root,
        Opening {
            mode: Mode::Task,
            ..a_handoff()
        },
        at("2026-12-27T11:00:00Z"),
    )
    .unwrap();
    let ending = Ending {
        report: Some(Report {
            outcome,
            ..done("Which form?")
        }),
        usage: None,
    };
    let now = at("2026-12-27T12:00:00Z");
    assert!(close_as(root, &task.id, ending, by, None, now).unwrap());
    task.id
}

/// #11059: its dispatch goes on, with the blocked report among its earlier ones.
#[test]
fn a_record_that_ended_blocked_is_open_again_as_its_task_starts_to_wait() {
    let (_dir, root) = project();
    let id = a_task_that_reported(&root, Outcome::Blocked, None);

    assert!(starts_waiting(&root, &id, 12).unwrap());

    let record = read(&root, &id).unwrap();
    assert!(record.running());
    assert_eq!(record.report, None);
    assert_eq!(record.waits.as_ref().map(|waits| waits.request), Some(12));
    assert_eq!(record.earlier.len(), 1);
    assert_eq!(record.earlier[0].at, "2026-12-27T12:00:00+00:00");
    assert_eq!(record.earlier[0].report.outcome, Outcome::Blocked);
    assert!(sound(&record));

    // Its wait over, it is not open again.
    assert!(wait_over(&root, &id, "It merged.", None, at("2026-12-27T13:00:00Z")).unwrap());
    assert!(!starts_waiting(&root, &id, 13).unwrap());
    assert!(!read(&root, &id).unwrap().running());
}

#[test]
fn a_record_that_ended_any_other_way_is_not_open_again_for_a_wait() {
    let (_dir, root) = project();
    for (outcome, by) in [
        (Outcome::Done, None),
        (Outcome::Failed, None),
        (Outcome::LastMessage, None),
        (Outcome::Blocked, Some(EndedBy::Person)),
        (Outcome::Blocked, Some(EndedBy::Unreported)),
    ] {
        let id = a_task_that_reported(&root, outcome, by);
        assert!(
            !starts_waiting(&root, &id, 12).unwrap(),
            "{outcome:?} {by:?}"
        );
        assert!(!read(&root, &id).unwrap().running(), "{outcome:?} {by:?}");
    }
}

/// #11132: the person is driving it, so its later `done` report ends it.
#[test]
fn a_blocked_task_the_person_took_over_does_not_start_to_wait() {
    let (_dir, root) = project();
    let id = a_task_that_reported(&root, Outcome::Blocked, None);
    assert!(read(&root, &id).unwrap().ended_blocked(), "precondition");
    assert!(kept_open(&root, &id).unwrap());

    assert!(!read(&root, &id).unwrap().ended_blocked());
    assert!(!starts_waiting(&root, &id, 12).unwrap());

    let record = read(&root, &id).unwrap();
    assert!(!record.running());
    assert_eq!(record.waits, None);
}

/// #11132.
#[test]
fn how_a_request_ended_keeps_every_field_a_newer_build_put_there() {
    use crate::requestended::How;
    let (_dir, root) = project();
    let id = waiting_fixture::waiting_task_fixture(&root).record.id;
    assert!(request_ended_as(&root, &id, "acme/app", How::Closed).unwrap());
    let file = path_of(&root, &id).unwrap();
    let stored = || {
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap()
    };
    let mut newer = crate::unknownkeys::as_a_newer_build_writes(&stored(), &[]);
    std::fs::write(&file, newer.to_string()).unwrap();

    assert!(request_ended_as(&root, &id, "acme/app", How::Merged).unwrap());

    newer["waits"]["ended_as"]["how"] = "merged".into();
    assert_eq!(stored(), newer);
}
