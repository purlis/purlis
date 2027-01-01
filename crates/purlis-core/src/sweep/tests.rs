// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;

use super::*;
use crate::finished::NotFinished;
use crate::forge::budget::VirtualClock;

const GB: u64 = 1_000_000_000;

fn a_line(trigger: Trigger) -> RemovedLine {
    RemovedLine {
        v: 1,
        id: ulid::Ulid::from_parts(1_764_000_000_000, 7),
        ts: "2026-11-29T09:12:03Z".to_owned(),
        repo: "purlis".to_owned(),
        title: Some("Fix the merge queue retry".to_owned()),
        branch_name: "fix-merge-queue-8015-ab12cd34".to_owned(),
        piece: "fix-merge-queue-8015-ab12cd34".to_owned(),
        base: "main".to_owned(),
        last_commit: LastCommit {
            sha: "9f31e19d".to_owned(),
            subject: "Retry once".to_owned(),
            at: "2026-11-28T18:00:00Z".to_owned(),
        },
        checkout_bytes: 1_400_000_000,
        why: RemovedWhy::PrMerged {
            number: 8015,
            forge: "github".to_owned(),
        },
        trigger,
        branch: BranchFate::Deleted,
        bytes_freed: None,
    }
}

#[test]
fn every_trigger_round_trips_through_the_removed_line() {
    let every = [
        (Trigger::PrMergeSeen(8015), "pr_merge_seen"),
        (Trigger::ChatClosed, "chat_closed"),
        (Trigger::ProjectOpened, "project_opened"),
        (Trigger::Timer, "timer"),
        (Trigger::You, "you"),
        (Trigger::Prune, "prune"),
        (Trigger::FirstSweep, "first_sweep"),
        (Trigger::SettingChanged, "setting_changed"),
        (Trigger::DiskWait, "disk_wait"),
    ];
    for (trigger, spelled) in every {
        let written = serde_json::to_value(a_line(trigger)).expect("a line writes");
        assert_eq!(
            written["trigger"], spelled,
            "{trigger:?} is spelled {spelled}"
        );
        match trigger {
            Trigger::PrMergeSeen(number) => assert_eq!(written["trigger_request"], number),
            _ => assert!(
                written.get("trigger_request").is_none(),
                "only a merge seen writes its request: {written}"
            ),
        }
        let read: RemovedLine = serde_json::from_value(written).expect("the line reads back");
        assert_eq!(read, a_line(trigger));
    }

    let mut unknown = serde_json::to_value(a_line(Trigger::Timer)).expect("a line writes");
    unknown["trigger"] = "something_later".into();
    assert!(
        serde_json::from_value::<RemovedLine>(unknown).is_err(),
        "an unknown spelling is an error, never a default"
    );
    let mut timer_with_a_request = serde_json::to_value(a_line(Trigger::Timer)).unwrap();
    timer_with_a_request["trigger_request"] = 8015.into();
    assert!(
        serde_json::from_value::<RemovedLine>(timer_with_a_request).is_err(),
        "only a merge seen carries a request"
    );
    let mut bare = a_line(Trigger::Timer);
    bare.title = None;
    let written = serde_json::to_value(&bare).expect("a line writes");
    for always in ["title", "bytes_freed"] {
        assert_eq!(
            written.get(always),
            Some(&serde_json::Value::Null),
            "{always} is written, as null where there is none"
        );
    }
    let mut no_number = serde_json::to_value(a_line(Trigger::PrMergeSeen(8015))).unwrap();
    no_number.as_object_mut().unwrap().remove("trigger_request");
    assert!(
        serde_json::from_value::<RemovedLine>(no_number).is_err(),
        "a merge seen with no request is refused, never read as some other request"
    );
}

fn folder(ws: &str, repo: &str, piece: &str) -> Folder {
    Folder {
        ws: ws.to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    }
}

#[test]
fn a_scope_names_the_workspace_in_each_folder() {
    let scope = Scope::Folders(vec![
        folder("smart-ide", "purlis", "fix-a"),
        folder("charter", "purlis", "fix-a"),
    ]);
    let Scope::Folders(folders) = &scope else {
        unreachable!("built as Folders")
    };
    assert_eq!(
        folders.iter().map(|f| f.ws.as_str()).collect::<Vec<_>>(),
        ["smart-ide", "charter"]
    );
    assert_ne!(
        folders[0], folders[1],
        "one repo and piece in two workspaces is two folders"
    );

    let every = Scope::Every {
        ws: vec!["smart-ide".to_owned(), "charter".to_owned()],
    };
    assert_eq!(every.workspaces(), ["smart-ide", "charter"]);
    assert_eq!(scope.workspaces(), ["smart-ide", "charter"]);
}

#[test]
fn a_swept_lists_each_kept_folder_with_its_reason() {
    let finished = folder("smart-ide", "purlis", "on-base");
    let held = folder("smart-ide", "purlis", "held");
    let dirty = folder("smart-ide", "purlis", "dirty");
    let readings = vec![
        (
            finished.clone(),
            Ok(Removal::Proposed(Because::NotChosenYet)),
        ),
        (
            held.clone(),
            Err(Kept::Held("an open chat holds it".to_owned())),
        ),
        (
            dirty.clone(),
            Err(Kept::Not(NotFinished::Uncommitted(vec!["a.md".to_owned()]))),
        ),
    ];
    let swept = Swept::of_readings(readings);
    assert_eq!(
        swept.proposed,
        [(finished, Removal::Proposed(Because::NotChosenYet))]
    );
    assert_eq!(
        swept.kept,
        [
            (held, Kept::Held("an open chat holds it".to_owned())),
            (
                dirty,
                Kept::Not(NotFinished::Uncommitted(vec!["a.md".to_owned()]))
            ),
        ]
    );
    assert!(swept.removed.is_empty() && swept.failed.is_empty());
}

#[test]
fn the_counting_records_fake_sees_every_call_and_writes_nothing() {
    let records = Counting::default();
    let seam: &dyn Records = &records;
    let mark = Mark {
        id: ulid::Ulid::from_parts(1, 2),
        folder: folder("smart-ide", "purlis", "fix-a"),
    };
    seam.step(
        &mark,
        Step::Removed {
            ts: "2026-11-29T09:12:03Z".to_owned(),
        },
    )
    .expect("a counted step");
    seam.removed(&a_line(Trigger::Prune))
        .expect("a counted line");
    assert!(seam.open_marks("smart-ide").expect("read").is_empty());
    assert!(seam.lock_mark(&mark).expect("tried").is_none());
    assert_eq!(
        records.calls(),
        Calls {
            step: 1,
            removed: 1,
            open_marks: 1,
            lock_mark: 1
        }
    );
}

#[test]
fn an_intent_record_that_cannot_be_read_is_an_error_never_nothing_open() {
    let records = Counting::failing(std::io::ErrorKind::InvalidData);
    let seam: &dyn Records = &records;
    let unread = seam
        .open_marks("smart-ide")
        .expect_err("an unreadable record is not an empty one (D26.11)");
    assert_eq!(unread.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(records.calls().open_marks, 1);
}

#[test]
fn a_mark_s_lock_that_cannot_be_opened_is_an_error_never_taken() {
    let records = Counting::failing(std::io::ErrorKind::PermissionDenied);
    let seam: &dyn Records = &records;
    let mark = Mark {
        id: ulid::Ulid::from_parts(1, 2),
        folder: folder("smart-ide", "purlis", "fix-a"),
    };
    let refused = seam
        .lock_mark(&mark)
        .expect_err("a lock that cannot be opened is not one another holds (D26.11)");
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(records.calls().lock_mark, 1);
}

#[test]
fn prune_by_a_chat_is_judged_by_a_chat_and_by_the_person_by_the_person() {
    let person = Who {
        session: None,
        persona: None,
        chat: None,
        host: "here".to_owned(),
        log: "here".to_owned(),
    };
    let chat = Who {
        chat: Some("01CHAT".to_owned()),
        ..person.clone()
    };
    let live: Vec<Live> = Vec::new();
    let own = crate::finished::Folder {
        repo: "purlis".to_owned(),
        piece: "fix-a".to_owned(),
    };
    let asker = |who, brokered, stands_in| Asker {
        who,
        live: Some(&live),
        brokered,
        stands_in,
    };
    let by_a_chat = |judged: piececlaim::Judged<'_>| matches!(judged, piececlaim::Judged::ByAChat(Some(l)) if l.is_empty());
    assert!(
        by_a_chat(asker(&chat, false, Some(&own)).judged()),
        "a chat's prune"
    );
    assert!(
        by_a_chat(asker(&person, true, None).judged()),
        "a brokered prune"
    );
    assert!(matches!(
        asker(&person, false, None).judged(),
        piececlaim::Judged::ByThePerson
    ));
    assert_eq!(asker(&chat, false, Some(&own)).stands_in, Some(&own));
}

#[test]
fn each_of_prunes_kept_reasons_maps_onto_one_kept_variant() {
    let gone = crate::finished::Folder {
        repo: "purlis".to_owned(),
        piece: "gone".to_owned(),
    };
    let clears = "its folder is already gone, and only git's record of it is left: `purlis \
                  worktree remove purlis gone` clears it";
    // Every reason prune keeps a folder for, as `prune.rs` said it before it printed from
    // `Kept` (7b8920d0ae), word for word: one copy of the words, in `Kept::from`, and this.
    let table: Vec<(PruneKept, &str, String)> = vec![
        (
            PruneKept::TaskNotEnded("Fix it".to_owned()),
            "Task",
            "its task 'Fix it' has not ended".to_owned(),
        ),
        (
            PruneKept::UnreadDispatchRecord("01REC".to_owned()),
            "Task",
            "a dispatch record purlis cannot read (01REC.json) names it: if no task works \
             there, move that file out of its folder"
                .to_owned(),
        ),
        (
            PruneKept::HeldOpen("a chat that has not said it is done holds it".to_owned()),
            "Held",
            "a chat that has not said it is done holds it".to_owned(),
        ),
        (
            PruneKept::HeldBy {
                by: "Fix it".to_owned(),
                why: "an open chat stands in it".to_owned(),
            },
            "HeldBy",
            "an open chat stands in it".to_owned(),
        ),
        (
            PruneKept::HeldNotKnown {
                why: "purlis does not know yet which chats are open".to_owned(),
                host: Some(crate::dispatchplace::HostUnknown::LinkLost),
            },
            "HeldNotKnown",
            "purlis does not know yet which chats are open".to_owned(),
        ),
        (
            PruneKept::StandsIn,
            "Held",
            "this chat stands in it".to_owned(),
        ),
        (
            PruneKept::NotFinished(NotFinished::LinkedInto(vec![
                "purlis · b".to_owned(),
                "site · c".to_owned(),
            ])),
            "Linked",
            "purlis · b and site · c links into it".to_owned(),
        ),
        (
            PruneKept::NotFinished(NotFinished::Uncommitted(vec!["a.md".to_owned()])),
            "Not",
            "it holds uncommitted changes (`a.md`)".to_owned(),
        ),
        (
            PruneKept::NotFinished(NotFinished::Ahead),
            "Not",
            "its branch holds commits its base does not have".to_owned(),
        ),
        (
            PruneKept::NotFinished(NotFinished::Unread(
                "the links of site could not be read".to_owned(),
            )),
            "Not",
            "the links of site could not be read".to_owned(),
        ),
        (
            PruneKept::GoneRecordAlone(gone.clone()),
            "Not",
            clears.to_owned(),
        ),
        (
            PruneKept::GoneTaskRunning(gone.clone()),
            "Task",
            clears.to_owned(),
        ),
        (
            PruneKept::GoneNotFinished(gone, NotFinished::Ahead),
            "Not",
            format!("{clears}, and its branch holds commits its base does not have"),
        ),
        (
            PruneKept::Locked(None),
            "Locked",
            "git's record of it is locked".to_owned(),
        ),
        (
            PruneKept::Locked(Some("for my\nown reasons".to_owned())),
            "Locked",
            "git's record of it is locked: \"for my own reasons\"".to_owned(),
        ),
        (
            PruneKept::GitLock(super::said::GIT_BUSY.to_owned()),
            "GitLock",
            "Git is busy in this folder".to_owned(),
        ),
        (
            PruneKept::Mounted(super::mounts::Kept::Mounted {
                at: std::path::PathBuf::from("/x"),
            }),
            "Mounted",
            "Another disk is mounted inside it, so purlis leaves it".to_owned(),
        ),
    ];
    let mut wrong = Vec::new();
    for (reason, variant, words) in table {
        let kept = Kept::from(reason.clone());
        let named = match &kept {
            Kept::Task(_) => "Task",
            Kept::Held(_) => "Held",
            Kept::HeldBy { .. } => "HeldBy",
            Kept::HeldNotKnown { .. } => "HeldNotKnown",
            Kept::Not(_) => "Not",
            Kept::Linked(_) => "Linked",
            Kept::Locked(_) => "Locked",
            Kept::GitLock(_) => "GitLock",
            Kept::Mounted(_) => "Mounted",
        };
        if named != variant {
            wrong.push(format!("{reason:?} maps onto {named}, not {variant}"));
        }
        if kept.why() != words {
            wrong.push(format!("{reason:?} says {:?}, not {words:?}", kept.why()));
        }
    }
    assert!(
        wrong.is_empty(),
        "each reason keeps one variant and prune's words:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn limits_default_holds_every_number_the_design_fixes() {
    let minute = Duration::from_secs(60);
    let hour = 60 * minute;
    let day = 24 * hour;
    let limits = Limits::default();
    assert_eq!(
        limits,
        Limits {
            disk: DiskRule {
                low_most: 50 * GB,
                low_part: 4,
                low_least_part: 10,
                floor_most: 15 * GB,
                floor_part: 10,
                step_most: 5 * GB,
                step_part: 20,
            },
            dormant_after: 7 * day,
            grace: day,
            unused_after: hour,
            settle: Duration::from_secs(10),
            settle_cap: Duration::from_secs(30),
            timer: 30 * minute,
            keep_for: 30 * day,
            watch_per_hour: 30,
            merge_by_head_per_hour: 60,
            coalesce: Duration::from_millis(250),
            coalesce_measuring: Duration::from_secs(1),
            prompt_floor: minute,
            merge_fetch_retry: minute,
            merge_fetch_retry_cap: hour,
            mergeability_retry: minute,
            mergeability_retry_cap: minute * 15,
            free_space_every: minute,
            clocks_apart: minute,
            clock_gap: 30 * day,
            observed_after_gap: day,
            expire_every: day,
            git_timeout: 2 * minute,
            measure_at_most_every: 2 * minute,
            measure_closed_every: 10 * minute,
            measure_quiet: Duration::from_secs(30),
            measure_at_once: 2,
            working_tree_reread: 10 * minute,
            readers: 8,
            host_answer_within: Duration::from_secs(2),
            folder_waits: Duration::from_secs(20),
            reserve: 1024 * 1024,
            index_lock_left_after: 10 * minute,
            manifest_depth: 64,
            restore_headroom: GB,
            rename_retries: 3,
            rename_retry_over: Duration::from_secs(1),
            set_aside_after: 3,
            reason_names_at_most: 5,
            deleters: 1,
            deleters_at_floor: 2,
            deleter_lock_retry: Duration::from_secs(30),
            deleter_lock_retry_most: 10 * minute,
            deleter_poll: Duration::from_millis(500),
            deleter_runs_at_most: hour,
            deleter_said_bytes: 4096,
            deleter_said_wait: Duration::from_secs(1),
            last_commit_bytes: 1024 * 1024,
            last_commit_chain: 50,
        }
    );
}

/// **The limits of a disk by its size** (D-DISK-7, #8347), from the table in `docs/disk.md`:
/// at 200 GB and more they are the numbers of before the rule scaled.
#[test]
fn a_disk_s_limits_scale_down_with_its_size_and_stand_from_200_gb() {
    let limits = Limits::default();
    // (the disk's size, low, floor, step, where a waiting task resumes), in GB
    let table = [
        (1_000, 100, 15, 5, 20),
        (387, 50, 15, 5, 20),
        (200, 50, 15, 5, 20),
        (100, 25, 10, 5, 15),
        (40, 10, 4, 2, 6),
        (20, 5, 2, 1, 3),
    ];
    for (size, low, floor, step, resume) in table {
        let on = limits.on_disk(size * GB);
        assert_eq!(
            (on.low, on.floor, on.step, on.resume()),
            (low * GB, floor * GB, step * GB, resume * GB),
            "on a disk of {size} GB"
        );
    }
}

/// **A disk of any size can stop being low**: the floor is under the low limit, and the low
/// limit plus a step is under the disk's size.
#[test]
fn on_a_disk_of_any_size_the_limits_let_go() {
    let limits = Limits::default();
    for size in [1, 5, 20, 40, 60, 100, 150, 199, 200, 500, 501, 8_000] {
        let on = limits.on_disk(size * GB);
        assert!(on.floor < on.low, "{size} GB: {on:?}");
        assert!(on.resume() <= on.low, "{size} GB: {on:?}");
        assert!(on.low + on.step < size * GB, "{size} GB: {on:?}");
    }
}

/// `source` with its comments, string literals and char literals blanked, lines kept: a
/// string's escapes, a raw string's hashes and a string across lines are followed.
fn code_only(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let ident_before = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                out.push(blank(chars[i]));
                i += 1;
            }
            out.push_str("  ");
            i += 2;
        } else if c == 'r' && matches!(next, Some('"' | '#')) && !ident_before {
            let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
            let close: Vec<char> = std::iter::once('"')
                .chain(std::iter::repeat_n('#', hashes))
                .collect();
            out.push_str(&" ".repeat(2 + hashes));
            i += 2 + hashes;
            while i < chars.len() && !chars[i..].starts_with(&close) {
                out.push(blank(chars[i]));
                i += 1;
            }
            out.push_str(&" ".repeat(close.len()));
            i += close.len();
        } else if c == '"' {
            out.push(' ');
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    out.push(' ');
                    i += 1;
                }
                if let Some(&c) = chars.get(i) {
                    out.push(blank(c));
                }
                i += 1;
            }
            out.push(' ');
            i += 1;
        } else if c == '\'' && next == Some('\\') {
            // An escaped char literal: '\'', '\n', '\u{..}'.
            let len = chars[i + 3..]
                .iter()
                .position(|c| *c == '\'')
                .map_or(1, |at| at + 4);
            out.push_str(&" ".repeat(len));
            i += len;
        } else if c == '\'' && chars.get(i + 2) == Some(&'\'') {
            out.push_str("   ");
            i += 3;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

#[test]
fn the_limit_scan_reads_past_strings_and_chars() {
    let code = code_only(concat!(
        "let a = \"a \\\" 30\";\n",
        "let b = '\"';\n",
        "let c = '\\'';\n",
        "let d = r#\"x \" 40\"#;\n",
        "let e = \"one\n 50 two\";\n",
        "/* 80 */ let f = 600; // 70\n",
    ));
    assert_eq!(
        numbers_in(&code),
        [(7, "600".to_owned())],
        "only the code's own number:\n{code}"
    );
}

/// The numbers written in `code`, by line, that are not 0 or 1.
fn numbers_in(code: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (at, line) in code.lines().enumerate() {
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let starts = bytes[i].is_ascii_digit()
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'));
            if !starts {
                i += 1;
                continue;
            }
            let from = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let number = &line[from..i];
            if !matches!(number, "0" | "1") {
                found.push((at + 1, number.to_owned()));
            }
        }
    }
    found
}

/// The files that hold a number of [`Limits`] in their code, each checked outside
/// `Limits::default`. A later ticket that adds `Schedule`, `Pressure` or the measure queue adds
/// its file here.
const LIMITED: [&str; 6] = [
    "src/sweep.rs",
    "src/sweep/merges.rs",
    "src/measure/queue.rs",
    "src/measure/disks.rs",
    "src/reposmodel.rs",
    "src/reposmodel/reasons.rs",
];

/// The files that read or declare a settings key.
const SETTINGS: [&str; 4] = [
    "src/settings.rs",
    "src/settings",
    "../../app/src-tauri/src/settings.rs",
    "../../app/src-tauri/src/projectsettings.rs",
];

fn files_under(at: &std::path::Path, into: &mut Vec<std::path::PathBuf>) {
    if at.is_dir() {
        for entry in std::fs::read_dir(at).expect("a readable folder").flatten() {
            files_under(&entry.path(), into);
        }
    } else if at.extension().is_some_and(|e| e == "rs") {
        into.push(at.to_owned());
    }
}

#[test]
fn no_limit_literal_outside_limits() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in LIMITED {
        let source = std::fs::read_to_string(root.join(file)).expect("a limited file");
        let code = code_only(&source);
        let (before, rest) = code
            .split_once("impl Default for Limits {")
            .unwrap_or((&code, ""));
        let after = rest.split_once("\n}\n").map_or("", |(_, after)| after);
        let skipped = before.lines().count() + rest.lines().count() - after.lines().count();
        let mut found: Vec<String> = numbers_in(before)
            .into_iter()
            .map(|(line, n)| format!("{file}:{line}: {n}"))
            .collect();
        found.extend(
            numbers_in(after)
                .into_iter()
                .map(|(line, n)| format!("{file}:{}: {n}", line + skipped - 1)),
        );
        assert!(
            found.is_empty(),
            "a number outside Limits::default; take it from sweep::Limits (R-002):\n{}",
            found.join("\n")
        );
        // `sweep.rs` holds `Limits::default`; every other file holds no number at all.
        assert!(
            !rest.is_empty() || file != "src/sweep.rs",
            "{file} holds Limits::default"
        );
    }

    let fields = [
        "low_most",
        "low_part",
        "low_least_part",
        "floor",
        "floor_most",
        "floor_part",
        "step_most",
        "step_part",
        "dormant_after",
        "grace",
        "unused_after",
        "settle",
        "settle_cap",
        "timer",
        "keep_for",
        "watch_per_hour",
        "merge_by_head_per_hour",
        "coalesce",
        "coalesce_measuring",
        "prompt_floor",
        "merge_fetch_retry",
        "merge_fetch_retry_cap",
        "mergeability_retry",
        "mergeability_retry_cap",
        "free_space_every",
        "clocks_apart",
        "clock_gap",
        "observed_after_gap",
        "expire_every",
        "git_timeout",
        "measure_at_most_every",
        "measure_closed_every",
        "measure_quiet",
        "measure_at_once",
        "working_tree_reread",
        "readers",
        "host_answer_within",
        "folder_waits",
        "restore_headroom",
        "rename_retries",
        "rename_retry_over",
        "set_aside_after",
        "reason_names_at_most",
        "last_commit_bytes",
        "last_commit_chain",
    ];
    let mut files = Vec::new();
    for place in SETTINGS {
        files_under(&root.join(place), &mut files);
    }
    assert!(files.len() > 3, "the settings files are found: {files:?}");
    for file in files {
        let source = std::fs::read_to_string(&file).expect("a settings file");
        for field in fields {
            assert!(
                !source.contains(&format!("\"{field}\"")),
                "{} names the limit {field} as a settings key: no limit is a setting (C69)",
                file.display()
            );
        }
    }
}

/// The files whose strings state no number of their own: each number a sentence there says is
/// one of [`Limits`]' (C69, R-280).
const LIMIT_FREE: [&str; 1] = ["src/reposmodel.rs"];

#[test]
fn no_reposmodel_string_holds_a_limit_literal() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in LIMIT_FREE {
        let source = std::fs::read_to_string(root.join(file)).expect("a limit-free file");
        let found: Vec<String> = numbers_in(&code_only(&source))
            .into_iter()
            .map(|(line, n)| format!("{file}:{line}: {n}"))
            .collect();
        assert!(
            found.is_empty(),
            "a number in the Repos view's model; take it from sweep::Limits (C69):\n{}",
            found.join("\n")
        );
    }
}

#[test]
fn a_mark_id_carries_the_injected_clock_s_time() {
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let first = mark_id(&clock).expect("a mark id");
    assert_eq!(first.timestamp_ms(), 1_764_000_000_000);
    clock.advance(1);
    let second = mark_id(&clock).expect("a mark id");
    assert_eq!(second.timestamp_ms(), 1_764_000_000_001);
    assert!(second > first, "a later mark sorts after an earlier one");
}

#[cfg(unix)]
#[test]
fn the_version_check_reads_any_other_v_as_newer_and_follows_no_link() {
    let at = |lines: &str| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("removing")).unwrap();
        std::fs::write(dir.path().join("removing/01J.jsonl"), lines).unwrap();
        // A link back above the store, which a walk that follows it never leaves.
        std::os::unix::fs::symlink(dir.path(), dir.path().join("removing/loop")).unwrap();
        let newer = newer_version_in(&[dir.path()]);
        (dir, newer)
    };
    for (lines, newer) in [
        ("{\"v\":1}\n", false),
        ("{\"v\":2}\n", true),
        ("{\"v\":\"2\"}\n", true),
        ("{\"v\":1.5}\n", true),
        ("{\"v\":1}\n{\"v\":2}", false),
        ("not json\n{\"step\":\"marked\"}\n", false),
    ] {
        let (_dir, answer) = at(lines);
        assert_eq!(answer.expect("the stores read"), newer, "{lines:?}");
    }
}

#[test]
fn each_commits_kind_deletes_or_keeps_its_branch() {
    use crate::finished::Commits;
    // Design §3.1's mapping under `DeleteReached` (R-063, D9.1): a branch goes only where its
    // commits reached its own base.
    let table: [(Commits, ItsBranch); 7] = [
        (
            Commits::OnBase,
            ItsBranch::Deleted("it is on its base".to_owned()),
        ),
        (
            Commits::Carried,
            ItsBranch::Deleted("it is carried by a squash merge".to_owned()),
        ),
        (
            Commits::InMergedRequest(7),
            ItsBranch::Deleted("its commits are in pull request 7, which merged".to_owned()),
        ),
        (
            Commits::InRequestMergedElsewhere(7),
            ItsBranch::Kept(BranchKept::MergedElsewhere(7)),
        ),
        (Commits::InHistory, ItsBranch::Kept(BranchKept::InHistory)),
        (
            Commits::InClosedRequestOnOrigin(12),
            ItsBranch::Kept(BranchKept::ClosedUnmerged(12)),
        ),
        (Commits::NoBranch, ItsBranch::None),
    ];
    for (commits, fate) in table {
        assert_eq!(
            its_branch(commits, BranchPolicy::DeleteReached),
            fate,
            "{commits:?}"
        );
        // Kept all, every branch is kept, as asked; a folder on no branch still has none.
        let kept = match commits {
            Commits::NoBranch => ItsBranch::None,
            _ => ItsBranch::Kept(BranchKept::Asked),
        };
        assert_eq!(
            its_branch(commits, BranchPolicy::KeepAll),
            kept,
            "{commits:?}"
        );
    }
    // Each kept reason has its spelling and its words.
    let said: Vec<(&str, String)> = [
        BranchKept::Asked,
        BranchKept::InHistory,
        BranchKept::ClosedUnmerged(12),
        BranchKept::MergedElsewhere(7),
    ]
    .iter()
    .map(|kept| (kept.spelled(), kept.why()))
    .collect();
    assert_eq!(
        said,
        [
            ("asked", "its branches were asked to be kept".to_owned()),
            ("in_history", "its base has changed it since".to_owned()),
            (
                "closed_unmerged",
                "its pull request 12 closed without merging, so its commits have not reached \
                 its base"
                    .to_owned()
            ),
            (
                "merged_elsewhere",
                "its pull request 7 merged into another base than its own".to_owned()
            ),
        ]
    );
}

#[test]
fn a_folder_listed_again_unlike_before_is_not_read_until_it_is_read_again() {
    // V2.4: an answer is the folder's only while the listing says the same of it. A folder
    // cut again under the same name on another branch, or gone since, is read afresh.
    // One whose branch only gained a commit (#8995) is the same folder: its answer stays.
    let at = |s| jiff::Timestamp::from_second(s).unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let listed = |piece: &str, branch: &str, gone: bool| ListedFolder {
        borrows_objects: false,
        folder: folder(piece),
        branch: Some(branch.to_owned()),
        path: std::path::PathBuf::from(format!("/p/{piece}")),
        gone,
        last_commit: None,
    };
    let listing = |folders: Vec<ListedFolder>| Heard::Listed {
        ws: "alpha".to_owned(),
        repos: vec!["api".to_owned()],
        folders,
    };
    let mut seen = sweeper::Seen::default();
    seen.heard(
        listing(vec![
            listed("same", "a", false),
            listed("recut", "old", false),
            listed("went", "w", false),
            listed("moved", "m", false),
        ]),
        at(1),
    );
    seen.heard(
        Heard::Read {
            ws: "alpha".to_owned(),
            answers: ["same", "recut", "went", "moved"]
                .map(|piece| (folder(piece), Ok(Removal::Proposed(Because::NotChosenYet))))
                .to_vec(),
            fates: Vec::new(),
        },
        at(2),
    );
    seen.heard(
        listing(vec![
            listed("same", "a", false),
            listed("recut", "feat", false),
            listed("went", "w", true),
            ListedFolder {
                borrows_objects: false,
                last_commit: Some(crate::reposmodel::Commit {
                    sha: "9f31e19d0c2b9f31e19d0c2b9f31e19d0c2b9f31".to_owned(),
                    subject: "One more".to_owned(),
                    at: at(3),
                }),
                ..listed("moved", "m", false)
            },
        ]),
        at(3),
    );
    let kept: Vec<&str> = seen.answers.keys().map(|f| f.piece.as_str()).collect();
    assert_eq!(kept, ["moved", "same"]);
}

#[test]
fn a_workspace_s_open_marks_are_kept_as_last_heard_and_no_other_s_are_touched() {
    // #8803, R-033: what the intent record last said of a workspace's open marks is what the
    // Repos view's model reads; a mark that ended is gone from it, another workspace's stays.
    let at = jiff::Timestamp::from_second(1).unwrap();
    let folder = |ws: &str, piece: &str| Folder {
        ws: ws.to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let removing = crate::reposmodel::Marked {
        by_you: true,
        set_aside: None,
        path_gone: false,
    };
    let mut seen = sweeper::Seen::default();
    seen.heard(
        Heard::Marks {
            ws: "alpha".to_owned(),
            marks: vec![
                (folder("alpha", "one"), removing.clone()),
                (folder("alpha", "two"), removing.clone()),
            ],
            set_aside: Vec::new(),
            removed: None,
        },
        at,
    );
    seen.heard(
        Heard::Marks {
            ws: "beta".to_owned(),
            marks: vec![(folder("beta", "three"), removing.clone())],
            set_aside: Vec::new(),
            removed: None,
        },
        at,
    );
    seen.heard(
        Heard::Marks {
            ws: "alpha".to_owned(),
            marks: vec![(folder("alpha", "two"), removing.clone())],
            set_aside: Vec::new(),
            removed: None,
        },
        at,
    );
    let open: Vec<&str> = seen.marks.keys().map(|f| f.piece.as_str()).collect();
    assert_eq!(open, ["two", "three"]);
}

/// **A read of a workspace's open marks begun before another never undoes it** (#8803, R-033;
/// the #8929 review's Must 2): a mark written and told while an older read is still scanning is
/// kept by the newer read, and the older one, applied after it, changes nothing. The same for a
/// release told while an older read that still holds the mark is out.
#[test]
fn a_read_of_the_open_marks_begun_earlier_never_undoes_a_later_one() {
    use std::sync::{Mutex, mpsc};
    let at = jiff::Timestamp::from_second(1).unwrap();
    let one = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "one".to_owned(),
    };
    let removing = crate::reposmodel::Marked {
        by_you: true,
        set_aside: None,
        path_gone: false,
    };
    let alpha = ["alpha".to_owned()];
    let open = |seen: &Mutex<sweeper::Seen>| -> Vec<Folder> {
        seen.lock().unwrap().marks.keys().cloned().collect()
    };
    // `before` is what the earlier read scans; `after` what the later one, begun while the
    // earlier was out, scans.
    let reads = sweeper::MarksReads::default();
    let interleaved = |seen: &Mutex<sweeper::Seen>,
                       before: Vec<(Folder, crate::reposmodel::Marked)>,
                       after: Vec<(Folder, crate::reposmodel::Marked)>| {
        let (scanning, scanned) = mpsc::channel();
        let (go, gone) = mpsc::channel();
        let (wss, reads) = (&alpha, &reads);
        std::thread::scope(|threads| {
            let earlier = threads.spawn(move || {
                reads.read(
                    seen,
                    wss,
                    || {
                        scanning.send(()).unwrap();
                        gone.recv().unwrap();
                        Ok(before.into())
                    },
                    at,
                )
            });
            scanned.recv().unwrap();
            assert!(
                reads.read(seen, &alpha, || Ok(after.into()), at),
                "the later read keeps its own"
            );
            go.send(()).unwrap();
            assert!(
                !earlier.join().unwrap(),
                "the earlier read, applied last, changes nothing"
            );
        });
    };

    let seen = Mutex::new(sweeper::Seen::default());
    interleaved(&seen, Vec::new(), vec![(one.clone(), removing.clone())]);
    assert_eq!(
        open(&seen),
        std::slice::from_ref(&one),
        "a mark told meanwhile stays"
    );

    interleaved(&seen, vec![(one.clone(), removing)], Vec::new());
    assert_eq!(
        open(&seen),
        Vec::<Folder>::new(),
        "a release told meanwhile stays"
    );
}

#[test]
fn a_request_s_forge_is_read_where_a_line_has_it_and_is_empty_where_it_has_none() {
    // #8165: lines written before it have no `forge` here, and both kinds must read.
    let read = |why: serde_json::Value| {
        let mut line = serde_json::to_value(a_line(Trigger::Timer)).expect("a line writes");
        line["why"] = why;
        serde_json::from_value::<RemovedLine>(line)
            .expect("the line reads")
            .why
    };
    for (written, forge) in [(None, ""), (Some("gitlab"), "gitlab")] {
        let mut elsewhere =
            serde_json::json!({"kind": "merged_elsewhere", "number": 12, "into": "release"});
        let mut closed = serde_json::json!({"kind": "closed_pushed", "number": 9});
        if let Some(written) = written {
            elsewhere["forge"] = written.into();
            closed["forge"] = written.into();
        }
        assert_eq!(
            read(elsewhere),
            RemovedWhy::MergedElsewhere {
                number: 12,
                into: "release".to_owned(),
                forge: forge.to_owned()
            }
        );
        assert_eq!(
            read(closed),
            RemovedWhy::ClosedPushed {
                number: 9,
                forge: forge.to_owned()
            }
        );
    }
    // What lets a purlis from before read a line that has one.
    assert_eq!(
        read(serde_json::json!({"kind": "on_base", "something_later": "x"})),
        RemovedWhy::OnBase
    );
}
