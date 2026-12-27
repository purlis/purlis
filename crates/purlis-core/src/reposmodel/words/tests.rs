// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! M1 (#8151): a row's words, built in Rust from its state and `sweep::Limits` (R-285, R-286,
//! R-003, R-454, R-284, R-297, E-7). The smoke cases are the #7997 prototype's
//! (`ReposView.prototype.smoke.test.tsx` at `2a4fe37d6b`), ported.

use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use super::*;
use crate::finished::NotFinished;
use crate::reposmodel::{
    Act, Busy, Facts, FolderNeedsYou, FolderRow, FolderState, Reading, Reason, ReasonKind,
    RequestRef, RowKind, RowOwner, RowWords, Size, WorkingKind,
};
use crate::sweep::{FailWhy, Kept, Limits, Removal, SetAsideWhy};

const GB: f64 = 1e9;

fn now() -> Timestamp {
    "2026-12-03T15:30:00Z".parse().expect("a time")
}

fn utc() -> Now {
    Now {
        at: now(),
        zone: TimeZone::UTC,
    }
}

fn ago(minutes: i64) -> Timestamp {
    now() - SignedDuration::from_mins(minutes)
}

fn a_row(branch: &str, state: FolderState) -> FolderRow {
    FolderRow {
        id: format!("branch 6:purlis/{branch}"),
        kind: RowKind::Branch,
        repo: "purlis".to_owned(),
        piece: Some(branch.to_owned()),
        branch: Some(branch.to_owned()),
        path: Some(format!("/plane/.worktrees/purlis/{branch}")),
        title: None,
        state,
        reasons: vec![],
        size: Size::NotMeasured,
        untouched_since: None,
        owner: None,
        last_commit: None,
        request: None,
        ahead: None,
        behind: None,
        changed: None,
        settling: None,
        busy: None,
        words: RowWords::default(),
        working: None,
        stale: false,
    }
}

fn said(row: &FolderRow) -> RowWords {
    words(row, &Limits::default(), &utc())
}

fn reason(kind: ReasonKind, in_window: &str) -> Reason {
    Reason {
        kind,
        in_window: in_window.to_owned(),
        next_step: None,
        act: None,
    }
}

fn needs(one: FolderNeedsYou) -> FolderState {
    FolderState::NeedsYou(vec![one])
}

fn held(by: &str) -> FolderState {
    FolderState::Finished(Removal::Held { by: by.to_owned() })
}

fn idle(days: u32) -> Option<WorkingKind> {
    Some(WorkingKind::Idle {
        dormant_in_days: days,
    })
}

// ---------------------------------------------------------------------------------------------
// R-285: the smoke cases.

/// **A row's words follow the prototype's smoke cases** (R-285): its name without an id tail
/// or a ticket, no second line for a lone number, the clamp per state, the trail and the one
/// act of a Needs-you row.
#[test]
fn row_words_follow_the_smoke_cases() {
    // The name: the title, its trailing ticket dropped; else the branch as words.
    let mut titled = a_row("fix-it-abcd1234", FolderState::Working);
    titled.title = Some("Prototype the narrowed file list 7998".to_owned());
    assert_eq!(said(&titled).name, "Prototype the narrowed file list");
    assert_eq!(
        said(&a_row(
            "4972-finish-strip-follow-ups-again-t7dxtpke",
            FolderState::Working
        ))
        .name,
        "Finish strip follow ups again",
        "the id tail and the leading ticket go"
    );
    assert_eq!(
        said(&a_row(
            "m61-7988-run-grant-refuse-the-listed-fam-abcd1234",
            FolderState::Working
        ))
        .name,
        "Run grant refuse",
        "a milestone and a ticket lead, the cut word and the words that lead somewhere go"
    );
    // A detached row has no branch: its folder's name, as words.
    let mut detached = a_row("x", FolderState::Unfinished);
    detached.kind = RowKind::Detached;
    detached.branch = None;
    detached.piece = Some("probe-the-cache-q1w2e3r4".to_owned());
    assert_eq!(said(&detached).name, "Probe the cache");

    // No second line where it would be a lone number.
    let mut lone = a_row("fix-lone", FolderState::Unfinished);
    lone.working = idle(4);
    lone.reasons = vec![reason(ReasonKind::Ahead, "8005")];
    assert_eq!(said(&lone).second, None, "a lone number is no second line");
    lone.reasons = vec![reason(ReasonKind::Ahead, "#8005 · 12")];
    assert_eq!(said(&lone).second, None, "nor a number with marks");

    // The clamp: 2 for Needs you and failed or held Finished rows, else 1.
    for (state, clamp) in [
        (needs(FolderNeedsYou::MergeWaiting { request: 8005 }), 2),
        (FolderState::Finished(Removal::Failed(FailWhy::InUse)), 2),
        (held("Review"), 2),
        (FolderState::Finished(Removal::Due), 1),
        (FolderState::Finished(Removal::OtherDisk), 1),
        (FolderState::Working, 1),
        (FolderState::Unfinished, 1),
        (FolderState::Gone, 1),
        (FolderState::Removing { by_you: true }, 1),
        (FolderState::NotRead, 1),
        (FolderState::Dormant { has_folder: true }, 1),
    ] {
        assert_eq!(said(&a_row("fix", state.clone())).clamp, clamp, "{state:?}");
    }

    // The trail: "3 behind" waiting on a pull request or dormant, "dormant in 4d" when idle.
    let mut waiting = a_row("fix-pr", FolderState::Unfinished);
    waiting.working = Some(WorkingKind::WaitingOnRequest);
    waiting.behind = Some(3);
    assert_eq!(said(&waiting).trail.as_deref(), Some("3 behind"));
    waiting.behind = Some(0);
    assert_eq!(said(&waiting).trail, None, "nothing behind says nothing");
    let mut dormant = a_row("fix-old", FolderState::Dormant { has_folder: true });
    dormant.behind = Some(12);
    assert_eq!(said(&dormant).trail.as_deref(), Some("12 behind"));
    let mut quiet = a_row("fix-quiet", FolderState::Unfinished);
    quiet.working = idle(4);
    quiet.untouched_since = Some(ago(3 * 24 * 60));
    assert_eq!(said(&quiet).trail.as_deref(), Some("dormant in 4d"));
    let away = a_row("fix-away", FolderState::Dormant { has_folder: false });
    assert_eq!(said(&away).trail.as_deref(), Some("no folder"));

    // The one act of each Needs-you row, and the words beside it (UI.3).
    let failed_at = ago(40);
    for (one, act, second) in [
        (
            FolderNeedsYou::Conflict { request: 8005 },
            "resolve",
            "#8005 conflicts with main. Resolve it, or ask its chat to.",
        ),
        (
            FolderNeedsYou::CheckFailed {
                request: 8005,
                check: "stories (WebKit)".to_owned(),
                at: failed_at,
            },
            "openCheck",
            "#8005: “stories (WebKit)” failed 40m ago.",
        ),
        (
            FolderNeedsYou::BehindDirty {
                behind: 12,
                changed: 7,
            },
            "startChat",
            "7 uncommitted files, 12 behind main, and no chat in it to finish them.",
        ),
        (
            FolderNeedsYou::BehindDirty {
                behind: 1,
                changed: 1,
            },
            "startChat",
            "1 uncommitted file, 1 behind main, and no chat in it to finish them.",
        ),
        (
            FolderNeedsYou::Unwired {
                layer: "ask rules".to_owned(),
            },
            "wireAgain",
            "This folder lacks the project's ask rules, so chats here run without them.",
        ),
        (
            FolderNeedsYou::MergeWaiting { request: 8005 },
            "mergeWorktree",
            "#8005 passed every check. Merging waits for you.",
        ),
    ] {
        let row = a_row("fix-needs", needs(one.clone()));
        let words = said(&row);
        assert_eq!(
            words.act,
            Some(Act::Offer(format!("{act}:{}", row.id))),
            "{one:?}"
        );
        assert_eq!(words.second.as_deref(), Some(second), "{one:?}");
    }
    // Only a Needs-you row carries an act.
    for state in [
        FolderState::Working,
        FolderState::Unfinished,
        FolderState::Finished(Removal::Due),
        held("Review"),
        FolderState::Gone,
    ] {
        assert_eq!(said(&a_row("fix", state.clone())).act, None, "{state:?}");
    }

    // A held finished row: its sentence, and the short form only Stays uses.
    let held_row = said(&a_row("fix-held", held("Review")));
    assert_eq!(
        held_row.second.as_deref(),
        Some("“Review” holds it. Close that chat, or mark the branch done.")
    );
    assert_eq!(held_row.short.as_deref(), Some("Held by “Review”"));
    assert_eq!(said(&a_row("fix", FolderState::Working)).short, None);

    // A chat working in a folder: said only where it is not the folder's own chat.
    let mut working = a_row("fix-live", FolderState::Working);
    working.working = Some(WorkingKind::ChatWorking {
        holder: Some("Review".to_owned()),
    });
    assert_eq!(
        said(&working).second.as_deref(),
        Some("“Review” is working in it")
    );
    working.owner = Some(RowOwner::Chat("Review".to_owned()));
    assert_eq!(said(&working).second, None, "its own chat says nothing");
}

/// **A name anyone could write is one plain line, cut at a word** (D28.14): a title is
/// chat-chosen text.
#[test]
fn a_row_s_title_is_said_as_one_short_plain_line() {
    let mut row = a_row("fix", FolderState::Working);
    row.title = Some(format!(
        "Fix it\n\u{202e}gnp\u{200b}.exe\u{0007} {}",
        "word ".repeat(40)
    ));
    let name = said(&row).name;
    assert!(
        name.chars()
            .all(|c| !c.is_control() && !purlis_unicode::invisible(c)),
        "{name:?}"
    );
    assert!(name.starts_with("Fix it gnp.exe word"), "{name:?}");
    assert!(name.chars().count() <= 80, "{name:?}");
    assert!(name.ends_with("word…"), "cut at a word: {name:?}");
    // A title of nothing that can be seen falls back to the branch.
    row.title = Some("\u{200b}\n".to_owned());
    assert_eq!(said(&row).name, "Fix");
}

/// **What the row has no room for is its tip** (R-285): ↑↓ on its base, uncommitted, the build
/// share and the branch, each only where it says something.
#[test]
fn a_row_s_tip_lists_what_the_row_does_not_show() {
    let mut row = a_row("fix-tip-abcd1234", FolderState::Unfinished);
    row.ahead = Some(2);
    row.behind = Some(3);
    row.changed = Some(1);
    row.size = Size::Known {
        total: 4.0 * GB,
        build_outputs: 2.5 * GB,
        measured_at: now(),
        stale: false,
    };
    assert_eq!(
        said(&row).tip,
        [
            "↑2 ↓3 on its base",
            "1 uncommitted",
            "2.5 GB of it build outputs",
            "fix-tip-abcd1234"
        ]
    );
    let bare = a_row("fix-bare", FolderState::Unfinished);
    assert_eq!(said(&bare).tip, ["fix-bare"]);
}

// ---------------------------------------------------------------------------------------------
// R-285: WorkingKind.

fn facts(finished: Option<Removal>, kept: Vec<Kept>) -> Facts {
    Facts {
        reading: Some(Reading { finished, kept }),
        ..Facts::default()
    }
}

/// **Each Working and Unfinished row is in its UI.3 sub-group** (R-285): a running task or a
/// holding chat is a chat working, an open request is waiting on a pull request, and a gone
/// row and every other Unfinished cause is idle, with the days until it is dormant.
#[test]
fn working_kind_places_each_row_in_its_sub_group() {
    let limits = Limits::default();
    let three_days = Some(ago(3 * 24 * 60));
    let kind = |facts: &Facts| working_kind(facts, three_days, &limits, now());

    assert_eq!(
        kind(&facts(
            None,
            vec![Kept::Task("its task has not ended".to_owned())]
        )),
        Some(WorkingKind::ChatWorking { holder: None })
    );
    assert_eq!(
        kind(&facts(
            Some(Removal::Held {
                by: "Review".to_owned()
            }),
            vec![Kept::Not(NotFinished::Uncommitted(vec!["a.md".to_owned()]))]
        )),
        Some(WorkingKind::ChatWorking {
            holder: Some("Review".to_owned())
        })
    );
    let mut open = facts(None, vec![Kept::Not(NotFinished::Ahead)]);
    open.open_request = Some(8015);
    assert_eq!(kind(&open), Some(WorkingKind::WaitingOnRequest));
    for cause in [
        NotFinished::Ahead,
        NotFinished::Uncommitted(vec!["a.md".to_owned()]),
        NotFinished::Unread("git did not say".to_owned()),
    ] {
        assert_eq!(
            kind(&facts(None, vec![Kept::Not(cause.clone())])),
            idle(4),
            "{cause:?}"
        );
    }
    let gone = Facts {
        gone: true,
        ..facts(None, vec![])
    };
    assert_eq!(kind(&gone), idle(4), "a gone row is idle");
    // Not in Working: none.
    assert_eq!(kind(&facts(Some(Removal::Due), vec![])), None);
    assert_eq!(kind(&Facts::default()), None, "not read yet");
    let needs_you = Facts {
        needs_you: vec![FolderNeedsYou::Conflict { request: 1 }],
        ..facts(None, vec![Kept::Not(NotFinished::Ahead)])
    };
    assert_eq!(kind(&needs_you), None);
    // Untouched past the limit: dormant in no days; untouched for a time not known, the whole
    // limit, as nothing says it has been untouched at all.
    assert_eq!(
        working_kind(
            &facts(None, vec![Kept::Not(NotFinished::Ahead)]),
            Some(ago(30 * 24 * 60)),
            &limits,
            now()
        ),
        idle(0)
    );
    assert_eq!(
        working_kind(
            &facts(None, vec![Kept::Not(NotFinished::Ahead)]),
            None,
            &limits,
            now()
        ),
        idle(7)
    );
}

// ---------------------------------------------------------------------------------------------
// E-7: times.

#[derive(serde::Deserialize)]
struct DayCases {
    cases: Vec<DayCase>,
}

#[derive(serde::Deserialize)]
struct DayCase {
    zone: String,
    at: Timestamp,
    now: Timestamp,
    said: String,
}

/// **Every time in a row's words takes one of three forms** (E-7): a compact age with the units
/// of `inboxRules.ts`'s `agoSaid`, a day by `day_said` (every case of `day_said.cases.json`,
/// the file U6's window helper reads too), or a local `HH:MM`.
#[test]
fn a_row_s_times_take_three_forms() {
    for (minutes, compact) in [
        (0, "now"),
        (1, "1m"),
        (40, "40m"),
        (59, "59m"),
        (60, "1h"),
        (125, "2h"),
        (24 * 60 - 1, "23h"),
        (24 * 60, "1d"),
        (4 * 24 * 60 + 5, "4d"),
    ] {
        assert_eq!(
            ago_said(SignedDuration::from_mins(minutes)),
            compact,
            "{minutes} minutes"
        );
    }

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/day_said.cases.json");
    let file = std::fs::read_to_string(&path).expect("the day cases");
    let cases: DayCases = serde_json::from_str(&file).expect("the day cases read");
    assert!(cases.cases.len() >= 6, "the cases are there");
    for case in &cases.cases {
        let zone = TimeZone::get(&case.zone).expect("a zone jiff knows");
        assert_eq!(
            day_said_in(case.at, case.now, &zone),
            case.said,
            "{} at {} seen {}",
            case.zone,
            case.at,
            case.now
        );
    }

    // A reset at 14:20 local reads "14:20".
    let tokyo = TimeZone::get("Asia/Tokyo").expect("a zone");
    let reset: Timestamp = "2026-12-03T05:20:00Z".parse().expect("a time");
    assert_eq!(time_said(reset, &tokyo), "14:20");
    assert_eq!(
        time_said(
            "2026-12-03T00:05:00Z".parse().expect("a time"),
            &TimeZone::UTC
        ),
        "00:05"
    );
}

// ---------------------------------------------------------------------------------------------
// R-286: the prototype's row logic, in Rust.

/// **The prototype's row logic runs in Rust** (R-286): `secondLine`, `trailWords`,
/// `stillHere`, `putAwayStays`, `removeStays`, `branchGoes` and `branchWords`, each with the
/// prototype's smoke cases.
#[test]
fn the_row_logic_runs_in_rust() {
    let limits = Limits::default();
    let at = utc();

    // branchWords.
    assert_eq!(
        branch_words("4972-finish-strip-follow-ups-again-t7dxtpke"),
        "Finish strip follow ups again"
    );
    assert_eq!(
        branch_words("m61-7988-run-grant-refuse-the-listed-fam-abcd1234"),
        "Run grant refuse"
    );
    assert_eq!(branch_words("dont-cut-the-isn-t-x"), "Dont cut the isn't x");

    // secondLine: none for a waiting, an idle with nothing to add or a dormant row.
    let mut waiting = a_row("fix-pr", FolderState::Unfinished);
    waiting.working = Some(WorkingKind::WaitingOnRequest);
    waiting.reasons = vec![reason(
        ReasonKind::OpenRequest,
        "Pull request #9001 is open.",
    )];
    assert_eq!(second_line(&waiting, &limits, &at), None);
    let mut quiet = a_row("fix-quiet", FolderState::Unfinished);
    quiet.working = idle(4);
    assert_eq!(second_line(&quiet, &limits, &at), None);
    assert_eq!(
        second_line(
            &a_row("fix-old", FolderState::Dormant { has_folder: true }),
            &limits,
            &at
        ),
        None
    );
    assert!(
        second_line(
            &a_row("fix", needs(FolderNeedsYou::Conflict { request: 9001 })),
            &limits,
            &at
        )
        .is_some_and(|s| s.contains("conflicts with main"))
    );
    assert_eq!(
        second_line(&a_row("fix", held("Review")), &limits, &at).as_deref(),
        Some("“Review” holds it. Close that chat, or mark the branch done.")
    );
    assert_eq!(
        second_line(
            &a_row("fix", FolderState::Finished(Removal::Due)),
            &limits,
            &at
        ),
        None
    );
    // A settling row says it goes in a moment.
    let mut settling = a_row("fix", FolderState::Finished(Removal::Due));
    settling.settling = Some(now());
    assert_eq!(
        second_line(&settling, &limits, &at).as_deref(),
        Some("Merged. purlis removes the folder in a moment.")
    );

    // trailWords.
    quiet.untouched_since = Some(ago(6 * 24 * 60 + 23 * 60));
    assert_eq!(
        trail_words(&quiet, &limits, &at).as_deref(),
        Some("dormant in 1h")
    );

    // stillHere: why a finished folder is still here, or nothing.
    assert_eq!(
        still_here(&a_row("fix", held("Review"))).as_deref(),
        Some("Held by “Review”")
    );
    assert_eq!(
        still_here(&a_row("fix", FolderState::Removing { by_you: false })).as_deref(),
        Some("Being removed")
    );
    assert_eq!(
        still_here(&a_row(
            "fix",
            FolderState::Finished(Removal::NotWorkedIn { restored: true })
        ))
        .as_deref(),
        Some("Restored by you")
    );
    assert_eq!(
        still_here(&a_row("fix", FolderState::Finished(Removal::Due))),
        None
    );
    assert_eq!(still_here(&a_row("fix", FolderState::Working)), None);

    // putAwayStays: every guard the sweep keeps.
    let mut live = a_row("fix-live", FolderState::Working);
    live.working = Some(WorkingKind::ChatWorking { holder: None });
    assert_eq!(
        put_away_stays(&live).as_deref(),
        Some("A chat is working in it")
    );
    assert_eq!(
        put_away_stays(&a_row("fix", held("Review"))).as_deref(),
        Some("Held by “Review”")
    );
    let mut dirty = a_row("fix-dirty", FolderState::Unfinished);
    dirty.changed = Some(3);
    assert_eq!(
        put_away_stays(&dirty).as_deref(),
        Some("3 uncommitted files")
    );
    dirty.changed = Some(1);
    assert_eq!(
        put_away_stays(&dirty).as_deref(),
        Some("1 uncommitted file")
    );
    let mut open = a_row(
        "fix-open",
        needs(FolderNeedsYou::Conflict { request: 9001 }),
    );
    open.request = Some(RequestRef {
        number: 9001,
        open: true,
    });
    assert_eq!(put_away_stays(&open).as_deref(), Some("#9001 is open"));
    assert_eq!(
        put_away_stays(&a_row("fix", FolderState::Removing { by_you: true })).as_deref(),
        Some("Being removed")
    );
    assert_eq!(
        put_away_stays(&a_row("fix", FolderState::Dormant { has_folder: true })),
        None
    );

    // removeStays: only a finished folder nobody holds goes; a restored one only when chosen.
    assert_eq!(remove_stays(&live, false).as_deref(), Some("Not finished"));
    assert_eq!(
        remove_stays(&a_row("fix", held("Review")), false).as_deref(),
        Some("Held by “Review”")
    );
    let restored = a_row(
        "fix",
        FolderState::Finished(Removal::NotWorkedIn { restored: true }),
    );
    assert_eq!(
        remove_stays(&restored, false).as_deref(),
        Some("Restored by you")
    );
    assert_eq!(remove_stays(&restored, true), None);
    assert_eq!(
        remove_stays(&a_row("fix", FolderState::Finished(Removal::Due)), false),
        None
    );
    assert_eq!(
        remove_stays(&a_row("fix", FolderState::Removing { by_you: true }), true).as_deref(),
        Some("Being removed")
    );

    // branchGoes: a finished branch row's branch is deleted; any other is kept.
    assert!(branch_goes(&a_row(
        "fix",
        FolderState::Finished(Removal::Due)
    )));
    assert!(!branch_goes(&live));
    let mut detached = a_row("x", FolderState::Finished(Removal::Due));
    detached.kind = RowKind::Detached;
    detached.branch = None;
    assert!(!branch_goes(&detached));
}

// ---------------------------------------------------------------------------------------------
// R-003: every number from `Limits`.

/// **Changing a limit changes every string that states it** (R-003, C69): a test `Limits` with
/// 5 days to dormant, and every `RowWords` string that states it follows.
#[test]
fn changing_a_limit_changes_every_string_that_states_it() {
    let limits = Limits {
        dormant_after: Duration::from_secs(5 * 24 * 60 * 60),
        ..Limits::default()
    };
    let mut quiet = a_row("fix-quiet", FolderState::Unfinished);
    quiet.untouched_since = Some(ago(24 * 60));
    quiet.working = working_kind(
        &facts(None, vec![Kept::Not(NotFinished::Ahead)]),
        quiet.untouched_since,
        &limits,
        now(),
    );
    assert_eq!(quiet.working, idle(4));
    assert_eq!(
        words(&quiet, &limits, &utc()).trail.as_deref(),
        Some("dormant in 4d")
    );
    let default = Limits::default();
    quiet.working = working_kind(
        &facts(None, vec![Kept::Not(NotFinished::Ahead)]),
        quiet.untouched_since,
        &default,
        now(),
    );
    assert_eq!(
        words(&quiet, &default, &utc()).trail.as_deref(),
        Some("dormant in 6d")
    );
    // No row word states the floor today; the floor's figure is said by `gb_said` alone.
    let floor = |size| gb_said(default.on_disk(size).floor as f64);
    assert_eq!(floor(400_000_000_000), "15 GB");
    assert_eq!(floor(20_000_000_000), "2.0 GB");
}

/// **`gb_said` says zero** (R-454): "0 GB", never nothing.
#[test]
fn gb_said_says_zero() {
    assert_eq!(gb_said(0.0), "0 GB");
    assert_eq!(gb_said(400_000.0), "1 MB", "a little is never nothing");
    assert_eq!(gb_said(0.25 * GB), "250 MB");
    assert_eq!(gb_said(2.46 * GB), "2.5 GB");
    assert_eq!(gb_said(253.0 * GB), "253 GB");
}

// ---------------------------------------------------------------------------------------------
// R-284 and R-297's later parts.

/// **A busy row carries no act** (R-284): its button cannot be pressed twice.
#[test]
fn a_busy_row_carries_no_act() {
    for busy in [
        Busy::Restoring,
        Busy::Clearing,
        Busy::Forgetting,
        Busy::PuttingBack,
        Busy::Cutting,
        Busy::Cloning,
        Busy::Starting,
    ] {
        let mut row = a_row("fix", needs(FolderNeedsYou::MergeWaiting { request: 8005 }));
        assert!(said(&row).act.is_some(), "not busy: it has one");
        row.busy = Some(busy);
        assert_eq!(said(&row).act, None, "{busy:?}");
    }
}

/// **A kept row's second line is its reason's window words where they add** (R-297): equal to
/// its `Reason`'s `in_window`, and empty where they would repeat its name.
#[test]
fn a_row_s_second_line_is_its_reason_s_window_words_where_it_adds() {
    let mut row = a_row("fix-kept", FolderState::Unfinished);
    row.working = idle(4);
    row.reasons = vec![reason(
        ReasonKind::Uncommitted,
        "Has uncommitted changes (`a.md`). Commit or discard them.",
    )];
    assert_eq!(
        said(&row).second.as_deref(),
        Some("Has uncommitted changes (`a.md`). Commit or discard them.")
    );
    row.title = Some("Fix kept".to_owned());
    row.reasons = vec![reason(ReasonKind::Ahead, "Fix kept")];
    assert_eq!(said(&row).second, None, "it would repeat the name");
    row.reasons = vec![reason(ReasonKind::Ahead, "")];
    assert_eq!(said(&row).second, None, "nothing to add");

    // A finished row's own reason, a gone row's and a set-aside one's: their words.
    let mut gone = a_row("fix-gone", FolderState::Gone);
    gone.working = idle(4);
    gone.reasons = vec![reason(
        ReasonKind::Gone,
        "Its folder is gone from the disk. Git still lists it.",
    )];
    assert_eq!(
        said(&gone).second.as_deref(),
        Some("Its folder is gone from the disk. Git still lists it.")
    );
    let mut aside = a_row(
        "fix-aside",
        FolderState::Finished(Removal::SetAside {
            why: SetAsideWhy::ChangedAfterRemoval,
            path: "/t/x".to_owned(),
        }),
    );
    aside.reasons = vec![reason(
        ReasonKind::SetAside,
        "purlis kept this folder aside.",
    )];
    assert_eq!(
        said(&aside).second.as_deref(),
        Some("purlis kept this folder aside.")
    );
    // A removing or not-read row draws none.
    let mut removing = a_row("fix", FolderState::Removing { by_you: true });
    removing.reasons = gone.reasons.clone();
    assert_eq!(said(&removing).second, None);
}

/// **A removing row is sent with its words** (R-299, C74): drawn in its place with its name,
/// and nothing to press, no second line and no trail; `tally` keeps it as a folder.
#[test]
fn a_removing_row_is_sent() {
    let mut row = a_row(
        "4972-finish-strip-follow-ups-again-t7dxtpke",
        FolderState::Removing { by_you: true },
    );
    row.behind = Some(3);
    row.untouched_since = Some(ago(3 * 24 * 60));
    row.reasons = vec![reason(
        ReasonKind::Ahead,
        "Has commits that are not merged.",
    )];
    let words = said(&row);
    assert_eq!(words.name, "Finish strip follow ups again");
    assert_eq!(
        (&words.act, &words.second, &words.trail),
        (&None, &None, &None)
    );
    row.words = words;
    let (_, totals) = crate::reposmodel::tally([&row], &|_| false);
    assert_eq!(
        totals.folders, 1,
        "it is sent and counted as a folder drawn"
    );
}

#[test]
fn a_needs_you_row_s_act_is_named_from_the_one_list_m2_registers() {
    // One verb per kind of Needs-you fact, each once, so M2 registers from this list and never
    // from a copy of the strings.
    let verbs: Vec<&str> = NeedsAct::ALL.iter().map(|act| act.verb()).collect();
    assert_eq!(
        verbs,
        [
            "resolve",
            "openCheck",
            "startChat",
            "wireAgain",
            "mergeWorktree",
            "landChange"
        ]
    );
    let conflict = FolderNeedsYou::Conflict { request: 8005 };
    assert_eq!(NeedsAct::of(&conflict), NeedsAct::Resolve);
    let row = a_row("fix-conflict", FolderState::NeedsYou(vec![conflict]));
    assert_eq!(
        words(&row, &Limits::default(), &utc()).act,
        Some(Act::Offer(NeedsAct::Resolve.offer(&row.id)))
    );
}

#[test]
fn a_title_ending_on_a_year_keeps_it_and_a_ticket_goes() {
    let titled = |title: &str| {
        let mut row = a_row("fix-name", FolderState::Unfinished);
        row.title = Some(title.to_owned());
        words(&row, &Limits::default(), &utc()).name
    };
    assert_eq!(titled("Release notes for 2026"), "Release notes for 2026");
    assert_eq!(titled("Release notes for #2026"), "Release notes for");
    assert_eq!(
        titled("Prototype the narrowed file list (7998)"),
        "Prototype the narrowed file list"
    );
}

#[test]
fn a_long_titled_row_s_own_chat_is_not_said_to_work_in_it() {
    // The sweep names a holder as one plain line, cut at a word: the row's own chat still.
    let long =
        "Repos view F1.2: the full state table, each state moved only by its mover, and more words";
    let holder = crate::finished::held::one_line(long).expect("words");
    let mut row = a_row("fix-own", FolderState::Working);
    row.owner = Some(RowOwner::Chat(long.to_owned()));
    row.working = Some(WorkingKind::ChatWorking {
        holder: Some(holder),
    });
    assert_eq!(second_line(&row, &Limits::default(), &utc()), None);
}

#[test]
fn an_unwired_row_says_the_copy_row_s_fixed_sentence() {
    let row = a_row(
        "fix-wired",
        FolderState::NeedsYou(vec![FolderNeedsYou::Unwired {
            layer: "skills\u{202e} and more".to_owned(),
        }]),
    );
    assert_eq!(
        words(&row, &Limits::default(), &utc()).second.as_deref(),
        Some("This folder lacks the project's ask rules, so chats here run without them.")
    );
}

#[test]
fn a_branch_its_words_strip_to_nothing_is_named_as_it_is() {
    let row = a_row("_", FolderState::Unfinished);
    assert_eq!(words(&row, &Limits::default(), &utc()).name, "_");
}

#[test]
fn text_anyone_could_write_loses_every_character_drawn_as_nothing() {
    // Each is `worktree::name::unseen` (R2.1's D28.14 test): the bidi overrides and isolates,
    // the zero-width ones, the byte-order mark, a tag, the grapheme joiner, a variation
    // selector, a Hangul filler.
    for hidden in [
        '\u{202e}',
        '\u{2066}',
        '\u{200b}',
        '\u{feff}',
        '\u{e0041}',
        '\u{034f}',
        '\u{fe0f}',
        '\u{3164}',
        '\u{180e}',
    ] {
        assert!(
            crate::worktree::name::unseen(hidden),
            "{:04x}",
            hidden as u32
        );
        let mut row = a_row("fix-plain", FolderState::Unfinished);
        row.title = Some(format!("Fix{hidden}it"));
        assert_eq!(
            words(&row, &Limits::default(), &utc()).name,
            "Fixit",
            "{:04x}",
            hidden as u32
        );
    }
}

/// **A 120-character hyphenated branch, as a chat's cut names it** (#8804): its ticket, its words
/// parted by hyphens, its id tail.
pub(in crate::reposmodel) const A_LONG_HYPHENATED_BRANCH: &str = "8804-when-a-person-clicks-a-branch-in-the-repos-view-the-sidebar-file-list-opens-narrowed-to-that-branch-folder-g0kzqdjs";

#[test]
fn a_folder_is_named_as_its_row_with_a_title_without_one_and_on_a_long_branch() {
    // D28.37: the listing the Explorer reads names a folder by the rule its row is named by.
    let titled = FolderRow {
        title: Some("Prototype the narrowed file list 7998".to_owned()),
        ..a_row("7998-narrow-the-explorer-t7dxtpke", FolderState::Unfinished)
    };
    let plain = a_row("7998-narrow-the-explorer-t7dxtpke", FolderState::Unfinished);
    let long = a_row(A_LONG_HYPHENATED_BRANCH, FolderState::Unfinished);
    let detached = FolderRow {
        branch: None,
        ..a_row("repos-view-rows-0000", FolderState::Unfinished)
    };
    let empty = FolderRow {
        branch: Some(String::new()),
        ..a_row("repos-view-rows-0000", FolderState::Unfinished)
    };
    let unseen = FolderRow {
        branch: Some("\u{200b}".to_owned()),
        ..a_row("repos-view-rows-0000", FolderState::Unfinished)
    };
    for row in [&titled, &plain, &long, &detached, &empty, &unseen] {
        assert_eq!(
            folder_name(
                row.title.as_deref(),
                row.branch.as_deref(),
                row.piece.as_deref()
            ),
            said(row).name,
            "{:?}",
            row.branch
        );
    }
    assert_eq!(said(&titled).name, "Prototype the narrowed file list");
    assert_eq!(said(&plain).name, "Narrow the explorer");
    assert_eq!(said(&unseen).name, "Repos view rows 0000");
}

#[test]
fn a_long_hyphenated_branch_is_named_in_words_that_end_at_a_word() {
    let name = said(&a_row(A_LONG_HYPHENATED_BRANCH, FolderState::Unfinished)).name;
    assert_eq!(
        name,
        "When a person clicks a branch in the repos view the sidebar file list opens…"
    );
}

#[test]
fn the_narrowed_head_s_story_reads_the_long_branch_s_name_as_core_makes_it() {
    // The story draws the name core makes, never one cleaned in the window (#8804).
    let name = said(&a_row(A_LONG_HYPHENATED_BRANCH, FolderState::Unfinished)).name;
    crate::reposmodel::tests::assert_snapshot(
        "../../app/src/aLongBranchNamed.json",
        &serde_json::json!({ "branch": A_LONG_HYPHENATED_BRANCH, "name": name }),
    );
}

#[test]
fn a_folder_whose_branch_is_said_as_nothing_is_named_by_its_own_name() {
    // D28.30: a name is never drawn empty; an empty branch is no branch, nor is one git accepts
    // made only of what draws as nothing (#8930's review).
    for branch in ["", "\u{200b}", "\u{200b}\u{feff}\u{2066}"] {
        assert_eq!(
            folder_name(None, Some(branch), Some("repos-view-rows")),
            "Repos view rows",
            "{branch:?}"
        );
    }
}

#[test]
fn a_folder_whose_branch_and_own_name_say_nothing_is_still_named() {
    // D28.30: with nothing to say, the fixed word, never "".
    assert_eq!(
        folder_name(None, Some("\u{200b}"), Some("\u{200b}")),
        "Unnamed folder"
    );
    assert_eq!(folder_name(None, None, None), "Unnamed folder");
}
