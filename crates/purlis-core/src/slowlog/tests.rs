// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn answer(n: u32) -> Slow {
    Slow::Answer {
        command: format!("command{n}"),
        ms: 1_000 + n,
        at: 1_793_000_000_000 + u64::from(n),
        hot: 3,
        phases: Vec::new(),
    }
}

#[test]
fn a_slow_answer_is_one_json_line_with_its_command_duration_time_and_hot_chats() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);

    record_in(&file, &answer(7)).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"answer\",\"command\":\"command7\",\"ms\":1007,\"at\":1793000000007,\"hot\":3}\n"
    );
}

#[test]
fn a_stall_is_written_with_the_hot_chats_the_tab_in_front_whether_a_view_was_opening_and_its_culprits()
 {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let counted = |name: &str, n| Counted {
        name: name.into(),
        n,
    };
    let stall = Slow::Stall {
        ms: 340,
        at: 1_793_000_000_000,
        window: "plane-2".into(),
        hot: 12,
        front: Some("steward 3".into()),
        opening: true,
        dark: false,
        render_ms: 230,
        terminal_ms: 90,
        react: vec![
            Rendered {
                name: "PlaneView".into(),
                ms: 230,
                self_ms: 20,
                commits: 3,
            },
            Rendered {
                name: "changes".into(),
                ms: 210,
                self_ms: 210,
                commits: 2,
            },
        ],
        events: vec![counted("plane-changed", 1)],
        listeners: vec![counted("plane-changed", 40)],
        answers: vec![counted("alertsEverywhere", 1)],
        marks: vec![counted("pane-mount", 2), counted("tab-switch", 1)],
    };

    record_in(&file, &stall).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"stall\",\"ms\":340,\"at\":1793000000000,\"window\":\"plane-2\",\
         \"hot\":12,\"front\":\"steward 3\",\"opening\":true,\"dark\":false,\"render_ms\":230,\
         \"terminal_ms\":90,\"react\":[{\"name\":\"PlaneView\",\"ms\":230,\"self_ms\":20,\"commits\":3},\
         {\"name\":\"changes\",\"ms\":210,\"self_ms\":210,\"commits\":2}],\
         \"events\":[{\"name\":\"plane-changed\",\"n\":1}],\
         \"listeners\":[{\"name\":\"plane-changed\",\"n\":40}],\
         \"answers\":[{\"name\":\"alertsEverywhere\",\"n\":1}],\
         \"marks\":[{\"name\":\"pane-mount\",\"n\":2},{\"name\":\"tab-switch\",\"n\":1}]}\n"
    );
    assert_eq!(recent_in(&file), vec![stall]);
}

#[test]
fn a_stall_written_before_its_culprits_were_kept_reads_back_naming_none() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    std::fs::write(
        &file,
        "{\"kind\":\"stall\",\"ms\":340,\"at\":1,\"hot\":12,\"front\":null,\"opening\":false}\n",
    )
    .unwrap();

    assert_eq!(
        recent_in(&file),
        vec![Slow::Stall {
            ms: 340,
            at: 1,
            window: String::new(),
            hot: 12,
            front: None,
            opening: false,
            dark: false,
            render_ms: 0,
            terminal_ms: 0,
            react: vec![],
            events: vec![],
            listeners: vec![],
            answers: vec![],
            marks: vec![],
        }]
    );
}

#[test]
fn entries_are_appended_oldest_first() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);

    record_in(&file, &answer(1)).unwrap();
    record_in(&file, &answer(2)).unwrap();

    assert_eq!(recent_in(&file), vec![answer(1), answer(2)]);
}

#[test]
fn the_log_is_made_with_its_folder_when_neither_is_there_yet() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Logs/dev.purlis.app").join(FILE);

    record_in(&file, &answer(1)).unwrap();

    assert_eq!(recent_in(&file), vec![answer(1)]);
}

#[test]
fn the_log_lives_in_the_apps_log_folder_beside_the_diagnostic_log() {
    let file = path_in(Some(std::path::PathBuf::from("/logs"))).unwrap();
    assert_eq!(file, std::path::PathBuf::from("/logs/slow.jsonl"));
}

#[test]
fn the_recent_entries_are_read_back_newest_last_and_none_when_there_is_no_log() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    assert_eq!(recent_in(&file), Vec::<Slow>::new());

    record_in(&file, &answer(1)).unwrap();
    record_in(&file, &answer(2)).unwrap();

    assert_eq!(recent_in(&file), vec![answer(1), answer(2)]);
}

#[test]
fn a_line_that_is_not_an_entry_is_passed_over_when_the_log_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    record_in(&file, &answer(1)).unwrap();
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("{\"kind\":\"answ\n");
    std::fs::write(&file, text).unwrap();
    record_in(&file, &answer(2)).unwrap();

    assert_eq!(recent_in(&file), vec![answer(1), answer(2)]);
}

#[test]
fn a_core_stall_is_written_with_the_command_that_held_the_main_thread() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let stall = Slow::CoreStall {
        ms: 1_250,
        at: 1_793_000_000_000,
        running: Some("chat_order".into()),
    };

    record_in(&file, &stall).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"core_stall\",\"ms\":1250,\"at\":1793000000000,\"running\":\"chat_order\"}\n"
    );
    assert_eq!(recent_in(&file), vec![stall]);
}

#[test]
fn a_core_command_is_written_with_when_it_was_received_and_how_long_it_held_the_main_thread() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let held = Slow::CoreCommand {
        command: "send_input".into(),
        ms: 140,
        at: 1_793_000_000_000,
    };

    record_in(&file, &held).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"core_command\",\"command\":\"send_input\",\"ms\":140,\"at\":1793000000000}\n"
    );
}

#[test]
fn a_slow_opening_is_one_json_line_naming_each_phase_it_passed_through() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let opening = Slow::Opening {
        ms: 4_300,
        at: 1_793_000_000_000,
        hot: 12,
        phases: vec![
            Took {
                name: "branch_cut".into(),
                ms: 900,
            },
            Took {
                name: "ready".into(),
                ms: 3_400,
            },
        ],
        start: Start::New,
    };

    record_in(&file, &opening).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"opening\",\"ms\":4300,\"at\":1793000000000,\"hot\":12,\
         \"phases\":[{\"name\":\"branch_cut\",\"ms\":900},{\"name\":\"ready\",\"ms\":3400}],\
         \"start\":\"new\"}\n"
    );
    assert_eq!(recent_in(&file), vec![opening]);
}

fn opening(n: u32) -> Slow {
    Slow::Opening {
        ms: 1_000 + n,
        at: u64::from(n),
        hot: 1,
        phases: Vec::new(),
        start: Start::New,
    }
}

fn stall_at(at: u64) -> Slow {
    Slow::Stall {
        ms: 340,
        at,
        window: "main".into(),
        hot: 12,
        front: None,
        opening: false,
        dark: false,
        render_ms: 0,
        terminal_ms: 0,
        react: vec![],
        events: vec![],
        listeners: vec![],
        answers: vec![],
        marks: vec![],
    }
}

fn line(slow: &Slow) -> String {
    serde_json::to_string(slow).unwrap()
}

#[test]
fn a_kind_at_its_cap_lets_its_own_oldest_go_and_no_other_kinds_row() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let cap = Kind::Opening.keeping().cap;

    record_in(&file, &stall_at(1)).unwrap();
    for n in 0..cap as u32 + 5 {
        record_in(&file, &opening(n)).unwrap();
    }

    let kept = recent_in(&file);
    assert_eq!(kept.len(), cap + 1);
    assert_eq!(kept.first(), Some(&stall_at(1)));
    assert_eq!(kept.get(1), Some(&opening(5)));
    assert_eq!(kept.last(), Some(&opening(cap as u32 + 4)));
}

#[test]
fn a_moment_under_its_kinds_threshold_is_not_written_and_one_at_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let from = |kind: Kind| kind.keeping().from_ms;
    let answer = |ms| Slow::Answer {
        command: "plane_sidebar".into(),
        ms,
        at: 1,
        hot: 0,
        phases: vec![],
    };
    let stall = |ms| match stall_at(1) {
        Slow::Stall {
            at,
            window,
            hot,
            front,
            opening,
            dark,
            render_ms,
            terminal_ms,
            react,
            events,
            listeners,
            answers,
            marks,
            ..
        } => Slow::Stall {
            ms,
            at,
            window,
            hot,
            front,
            opening,
            dark,
            render_ms,
            terminal_ms,
            react,
            events,
            listeners,
            answers,
            marks,
        },
        _ => unreachable!(),
    };
    let core_stall = |ms| Slow::CoreStall {
        ms,
        at: 1,
        running: None,
    };
    let held = |ms| Slow::CoreCommand {
        command: "send_input".into(),
        ms,
        at: 1,
    };
    let opening = |ms| Slow::Opening {
        ms,
        at: 1,
        hot: 0,
        phases: vec![],
        start: Start::New,
    };
    // A span's time is its time in line and its work together.
    let span = |work_ms| Slow::AnswerSpan {
        command: "chat_order".into(),
        class: "model".into(),
        queued_ms: 100,
        work_ms,
        at: 1,
    };
    let under = [
        answer(from(Kind::Answer) - 1),
        stall(from(Kind::Stall) - 1),
        core_stall(from(Kind::CoreStall) - 1),
        held(from(Kind::CoreCommand) - 1),
        opening(from(Kind::Opening) - 1),
        span(from(Kind::AnswerSpan) - 101),
        typing(from(Kind::Typing) - 1),
    ];
    let at = [
        answer(from(Kind::Answer)),
        stall(from(Kind::Stall)),
        core_stall(from(Kind::CoreStall)),
        held(from(Kind::CoreCommand)),
        opening(from(Kind::Opening)),
        span(from(Kind::AnswerSpan) - 100),
        Slow::Visibility {
            at: 1,
            window: "main".into(),
            visible: true,
        },
        Slow::AnswerSummary {
            at: 1,
            since: 0,
            commands: vec![],
        },
        work_start(0),
        typing(from(Kind::Typing)),
    ];

    for slow in under.iter().chain(&at) {
        record_in(&file, slow).unwrap();
    }

    assert_eq!(recent_in(&file), at.to_vec());
}

#[test]
fn the_thresholds_are_the_ones_each_writer_held_to_before_they_were_the_logs() {
    let from = |kind: Kind| kind.keeping().from_ms;
    // The window's 1 s answer and 200 ms stall (`app/src/slowLog.ts`), the core's 200 ms
    // stall and 100 ms command (`mainwatch.rs`), and a new chat's 1 s opening (`opening.rs`).
    assert_eq!(from(Kind::Answer), 1_000);
    assert_eq!(from(Kind::Stall), 200);
    assert_eq!(from(Kind::CoreStall), 200);
    assert_eq!(from(Kind::CoreCommand), 100);
    assert_eq!(from(Kind::Opening), 1_000);
    // A window read's p99 target (#7889): a span past it is a miss worth a line.
    assert_eq!(from(Kind::AnswerSpan), 200);
    // Written whatever their time: they have none.
    assert_eq!(from(Kind::Visibility), 0);
    assert_eq!(from(Kind::AnswerSummary), 0);
    // Written whatever its time: a median of the slow ones alone is not the bar's.
    assert_eq!(from(Kind::WorkStart), 0);
    // Twice L1's 50 ms, key to screen (`app/src/typingTimes.ts`).
    assert_eq!(from(Kind::Typing), 100);
}

/// **Stall and answer rows keep at least the 2.3 h they covered on 2026-11-27** (#7891). Then
/// every kind shared one cut to the newest 1,000 rows, which held 2.3 h with 14 to 56 hot
/// chats: at most 1,000 of either in that time. With a cap of its own each keeps 1,000, so no
/// row of another kind, the answer spans and visibility changes added since included, can cut
/// into the hours they cover.
#[test]
fn stall_and_answer_rows_keep_the_hours_they_covered_however_many_rows_of_other_kinds_come() {
    const HOURS: f64 = 2.3;
    const TODAY: u32 = 1_000;
    let start = 1_793_000_000_000_u64;
    let at = |n: u32| start + (f64::from(n) * HOURS * 3_600_000.0 / f64::from(TODAY)) as u64;
    let mut lines = Vec::new();
    for n in 0..TODAY {
        lines.push(line(&stall_at(at(n))));
        lines.push(line(&Slow::Answer {
            command: format!("command{n}"),
            ms: 1_250,
            at: at(n),
            hot: 30,
            phases: vec![],
        }));
    }
    let after = at(TODAY);
    for n in 0..10_000_u32 {
        let at = after + u64::from(n);
        lines.push(line(&Slow::AnswerSpan {
            command: "sandbox_state".into(),
            class: "git".into(),
            queued_ms: 0,
            work_ms: 872,
            at,
        }));
        lines.push(line(&Slow::Visibility {
            at,
            window: "main".into(),
            visible: n % 2 == 0,
        }));
        lines.push(line(&Slow::CoreStall {
            ms: 250,
            at,
            running: None,
        }));
        lines.push(line(&Slow::CoreCommand {
            command: "x".into(),
            ms: 140,
            at,
        }));
        lines.push(line(&opening(n)));
        lines.push(line(&Slow::AnswerSummary {
            at,
            since: at,
            commands: vec![],
        }));
    }

    let kept: Vec<Slow> = kept(lines.iter().map(String::as_str))
        .into_iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();

    let span = |kind: Kind| {
        let ats: Vec<u64> = kept
            .iter()
            .filter(|slow| slow.kind() == kind)
            .map(Slow::at)
            .collect();
        (
            ats.len(),
            (ats.iter().max().unwrap() - ats.iter().min().unwrap()) as f64 / 3_600_000.0,
        )
    };
    for kind in [Kind::Stall, Kind::Answer] {
        let (rows, hours) = span(kind);
        assert_eq!(rows, TODAY as usize, "{kind:?}");
        assert!(hours >= HOURS - 0.01, "{kind:?} covers {hours:.2} h");
    }
}

#[test]
fn a_line_written_by_a_kind_this_build_does_not_know_is_let_go_when_the_log_is_cut() {
    let lines = [
        "{\"kind\":\"from_the_future\",\"at\":1}",
        "{\"kind\":\"answ",
    ];
    assert_eq!(kept(lines), Vec::<&str>::new());
}

#[test]
fn a_stall_written_with_the_scripts_webkit_never_named_reads_back_without_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    std::fs::write(
        &file,
        "{\"kind\":\"stall\",\"ms\":340,\"at\":1,\"hot\":12,\"front\":null,\"opening\":false,\
         \"dark\":false,\"react\":[{\"name\":\"PlaneView\",\"ms\":210}],\"events\":[],\
         \"answers\":[],\"scripts\":[{\"name\":\"TimerHandler\",\"ms\":290}]}\n",
    )
    .unwrap();

    assert_eq!(
        recent_in(&file),
        vec![Slow::Stall {
            ms: 340,
            at: 1,
            window: String::new(),
            hot: 12,
            front: None,
            opening: false,
            dark: false,
            render_ms: 0,
            terminal_ms: 0,
            react: vec![Rendered {
                name: "PlaneView".into(),
                ms: 210,
                self_ms: 0,
                commits: 0,
            }],
            events: vec![],
            listeners: vec![],
            answers: vec![],
            marks: vec![],
        }]
    );
}

#[test]
fn a_visibility_change_is_one_json_line_with_when_which_window_and_whether_it_can_be_seen() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let hidden = Slow::Visibility {
        at: 1_793_000_000_000,
        window: "plane-2".into(),
        visible: false,
    };

    record_in(&file, &hidden).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"visibility\",\"at\":1793000000000,\"window\":\"plane-2\",\"visible\":false}\n"
    );
    assert_eq!(recent_in(&file), vec![hidden]);
}

#[test]
fn an_answer_span_is_one_json_line_with_its_command_class_time_in_line_and_work() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let span = Slow::AnswerSpan {
        command: "sandbox_state".into(),
        class: "git".into(),
        queued_ms: 40,
        work_ms: 832,
        at: 1_793_000_000_000,
    };

    record_in(&file, &span).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"answer_span\",\"command\":\"sandbox_state\",\"class\":\"git\",\
         \"queued_ms\":40,\"work_ms\":832,\"at\":1793000000000}\n"
    );
    assert_eq!(recent_in(&file), vec![span]);
}

#[test]
fn an_answer_summary_is_one_json_line_with_each_commands_count_median_and_99th_percentile() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let summary = Slow::AnswerSummary {
        at: 1_793_003_600_000,
        since: 1_793_000_000_000,
        commands: vec![Spread {
            command: "sandbox_state".into(),
            class: "git".into(),
            n: 133,
            p50_ms: 872,
            p99_ms: 2_400,
        }],
    };

    record_in(&file, &summary).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"answer_summary\",\"at\":1793003600000,\"since\":1793000000000,\
         \"commands\":[{\"command\":\"sandbox_state\",\"class\":\"git\",\"n\":133,\
         \"p50_ms\":872,\"p99_ms\":2400}]}\n"
    );
    assert_eq!(recent_in(&file), vec![summary]);
}

fn work_start(ms: u32) -> Slow {
    Slow::WorkStart {
        ms,
        at: 1_793_000_000_000,
        release: "0.5.3".into(),
    }
}

#[test]
fn a_work_start_is_one_json_line_with_how_long_when_and_the_release_and_nothing_of_the_item() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);

    record_in(&file, &work_start(42_000)).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"work_start\",\"ms\":42000,\"at\":1793000000000,\"release\":\"0.5.3\"}\n"
    );
    assert_eq!(recent_in(&file), vec![work_start(42_000)]);
}

fn typing(ms: u32) -> Slow {
    Slow::Typing {
        ms,
        at: 1_793_000_000_000,
        since: 1_792_999_990_000,
        window: "main".into(),
        keys: 12,
        streaming: 3,
        hops: vec![Hop {
            name: "echo".into(),
            n: 12,
            p50_ms: 20,
            p99_ms: 310,
        }],
        hot: 4,
        front: Some("steward 3".into()),
        opening: false,
        render_ms: 90,
        terminal_ms: 2,
        react: vec![],
        events: vec![],
        listeners: vec![],
        answers: vec![],
        marks: vec![],
    }
}

#[test]
fn a_typing_line_holds_times_and_counts_and_nothing_that_was_typed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);

    record_in(&file, &typing(310)).unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"kind\":\"typing\",\"ms\":310,\"at\":1793000000000,\"since\":1792999990000,\
         \"window\":\"main\",\"keys\":12,\"streaming\":3,\"hops\":[{\"name\":\"echo\",\"n\":12,\
         \"p50_ms\":20,\"p99_ms\":310}],\"hot\":4,\"front\":\"steward 3\",\"opening\":false,\
         \"render_ms\":90,\"terminal_ms\":2,\"react\":[],\"events\":[],\"listeners\":[],\
         \"answers\":[],\"marks\":[]}\n"
    );
    assert_eq!(recent_in(&file), vec![typing(310)]);
}

#[test]
fn a_visibility_line_written_before_it_named_its_window_reads_back_with_none() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    std::fs::write(
        &file,
        "{\"kind\":\"visibility\",\"at\":1,\"visible\":true}\n",
    )
    .unwrap();

    assert_eq!(
        recent_in(&file),
        vec![Slow::Visibility {
            at: 1,
            window: String::new(),
            visible: true,
        }]
    );
}

#[test]
fn each_kinds_name_is_the_tag_its_line_is_written_with() {
    let one_of_each = [
        answer(1),
        stall_at(1),
        Slow::CoreStall {
            ms: 200,
            at: 1,
            running: None,
        },
        Slow::CoreCommand {
            command: "send_input".into(),
            ms: 100,
            at: 1,
        },
        opening(1),
        Slow::Visibility {
            at: 1,
            window: "main".into(),
            visible: true,
        },
        Slow::AnswerSpan {
            command: "sandbox_state".into(),
            class: "git".into(),
            queued_ms: 0,
            work_ms: 200,
            at: 1,
        },
        Slow::AnswerSummary {
            at: 1,
            since: 0,
            commands: vec![],
        },
        work_start(1),
        typing(100),
    ];
    let mut seen = std::collections::HashSet::new();
    for slow in &one_of_each {
        assert_eq!(kind_of(&line(slow)), Some(slow.kind()), "{}", line(slow));
        seen.insert(slow.kind());
    }
    // Each of the ten kinds, once.
    assert_eq!(seen.len(), one_of_each.len());
}

#[test]
fn an_opening_written_before_its_start_was_kept_reads_as_a_new_chats() {
    let line = "{\"kind\":\"opening\",\"ms\":4300,\"at\":1,\"hot\":2,\"phases\":[]}";

    let read: Slow = serde_json::from_str(line).unwrap();

    assert_eq!(
        read,
        Slow::Opening {
            ms: 4_300,
            at: 1,
            hot: 2,
            phases: Vec::new(),
            start: Start::New,
        }
    );
}

/// A stall as the window writes one in a busy frame: each of its lists at its top five.
fn busy_stall(at: u64) -> Slow {
    let counted = |what: &str| {
        (0..5)
            .map(|n| Counted {
                name: format!("{what}-{n}"),
                n: 40 + n,
            })
            .collect::<Vec<_>>()
    };
    Slow::Stall {
        ms: 340,
        at,
        window: "plane-2".into(),
        hot: 28,
        front: Some("steward 3".into()),
        opening: false,
        dark: false,
        render_ms: 230,
        terminal_ms: 90,
        react: (0..5)
            .map(|n| Rendered {
                name: format!("chat pane (focused) {n}"),
                ms: 120,
                self_ms: 20,
                commits: 3,
            })
            .collect(),
        events: counted("terminal-output"),
        listeners: counted("plane-changed"),
        answers: counted("alertsEverywhere"),
        marks: counted("pane-mount"),
    }
}

/// **A log at every kind's cap**, as one on a busy machine is after a few hours: each kind's
/// newest up to its cap, the summaries each at [`answers::MOST_COMMANDS`] commands.
fn a_full_log(file: &Path) {
    let mut text = String::new();
    let mut push = |slow: Slow| {
        text.push_str(&line(&slow));
        text.push('\n');
    };
    for n in 0..1_000_u64 {
        push(busy_stall(n));
        push(Slow::Answer {
            command: "plane_sidebar".into(),
            ms: 1_250,
            at: n,
            hot: 28,
            phases: vec![],
        });
        push(Slow::AnswerSpan {
            command: "sandbox_state".into(),
            class: "git".into(),
            queued_ms: 0,
            work_ms: 872,
            at: n,
        });
    }
    for n in 0..300_u64 {
        push(Slow::CoreStall {
            ms: 250,
            at: n,
            running: Some("chat_order > waiting on a lock at app/src-tauri/src/planes.rs:1".into()),
        });
        push(Slow::CoreCommand {
            command: "send_input".into(),
            ms: 140,
            at: n,
        });
        push(Slow::Visibility {
            at: n,
            window: "main".into(),
            visible: n % 2 == 0,
        });
    }
    for n in 0..100_u32 {
        push(opening(n));
    }
    for n in 0..200_u64 {
        push(Slow::AnswerSummary {
            at: n,
            since: n,
            commands: (0..answers::MOST_COMMANDS)
                .map(|c| Spread {
                    command: format!("command_number_{c}"),
                    class: "window".into(),
                    n: 1_234,
                    p50_ms: 12,
                    p99_ms: 480,
                })
                .collect(),
        });
    }
    std::fs::write(file, text).unwrap();
}

/// **A record in a full log reads it once and writes it whole once in half a cap** (#8319).
/// Until then each record read the whole log and, with any kind at its cap, wrote it again whole:
/// 72 ms of a record's 125 ms in a full log of 2.3 MB, measured below, and the window waited.
#[test]
fn a_record_in_a_full_log_is_appended_reading_it_once_and_cutting_it_once_in_half_a_cap() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    a_full_log(&file);
    let cap = Kind::Stall.keeping().cap;
    let mut log = Log::at(file.clone());

    for n in 0..cap as u64 {
        log.append(&busy_stall(10_000 + n)).unwrap();
    }

    assert_eq!(log.reads, 1, "the log is read once, to count it");
    // At its cap already, it passes half its cap again once in a cap's more.
    assert_eq!(
        log.cuts, 1,
        "the log is written whole once in half a cap of stalls"
    );
}

#[test]
fn between_cuts_a_kind_holds_at_most_half_its_cap_again_and_a_read_gives_its_newest_up_to_its_cap()
{
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let cap = Kind::Opening.keeping().cap;
    let mut log = Log::at(file.clone());

    for n in 0..3 * cap as u32 + 7 {
        log.append(&opening(n)).unwrap();
        let held = std::fs::read_to_string(&file).unwrap().lines().count();
        assert!(held <= Log::cut_at(cap), "{held} openings after {n}");
    }

    let read = recent_in(&file);
    assert_eq!(read.len(), cap);
    assert_eq!(read.first(), Some(&opening(2 * cap as u32 + 7)));
    assert_eq!(read.last(), Some(&opening(3 * cap as u32 + 6)));
}

#[test]
fn a_log_whose_last_line_was_cut_short_gets_its_own_line_back_before_the_writers_first() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    std::fs::write(&file, format!("{}\n{{\"kind\":\"answ", line(&answer(1)))).unwrap();
    let mut log = Log::at(file.clone());

    log.append(&answer(2)).unwrap();
    log.append(&answer(3)).unwrap();

    assert_eq!(recent_in(&file), vec![answer(1), answer(2), answer(3)]);
}

/// **Where one record's time goes in a full log** (#8319): evidence, never a gate (#7889's
/// rules); run with `--release -- --nocapture` to read it. The parts of a cut, and a record's
/// whole by the writer, which only appends.
#[test]
fn where_a_records_time_goes_in_a_full_log() {
    use std::io::Write as _;
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    a_full_log(&file);
    let size = std::fs::metadata(&file).unwrap().len();

    let began = Instant::now();
    let was = std::fs::read_to_string(&file).unwrap();
    let read = began.elapsed();
    let began = Instant::now();
    let each = counted(was.lines());
    let counted = began.elapsed();
    let began = Instant::now();
    let keep = kept(was.lines());
    let cut = began.elapsed();
    let mut log = Log::at(file.clone());
    log.append(&busy_stall(9_999)).unwrap();
    let mut whole = Vec::new();
    for n in 0..200 {
        let began = Instant::now();
        log.append(&busy_stall(10_000 + n)).unwrap();
        whole.push(began.elapsed());
    }
    whole.sort();
    let began = Instant::now();
    log.cut().unwrap();
    let rewritten = began.elapsed();
    writeln!(
        std::io::stderr(),
        "{size} bytes, {} lines ({} kinds): read {read:?}, kinds parsed {counted:?}, cut \
         {cut:?} to {} lines, written whole {rewritten:?}; an append p50 {:?} max {:?}",
        was.lines().count(),
        each.len(),
        keep.len(),
        whole[whole.len() / 2],
        whole[whole.len() - 1],
    )
    .unwrap();
}
