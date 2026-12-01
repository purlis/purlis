// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use proptest::prelude::*;

use super::*;
use crate::finished::NotFinished;
use crate::settings::Source;
use crate::sweep::{Because, FailWhy, Swept};

const GB: f64 = 1e9;

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_764_000_000 + seconds).expect("a time")
}

fn proposed() -> Removal {
    Removal::Proposed(Because::NotChosenYet)
}

fn held(by: &str) -> Kept {
    Kept::Held(by.to_owned())
}

fn held_by(title: &str) -> Removal {
    Removal::Held {
        by: title.to_owned(),
    }
}

/// The facts of a folder whose first reading found `finished` and `kept`.
fn read(finished: Option<Removal>, kept: Vec<Kept>) -> Facts {
    Facts {
        reading: Some(Reading { finished, kept }),
        ..Facts::default()
    }
}

fn a_mark() -> Marked {
    Marked {
        by_you: false,
        set_aside: None,
    }
}

fn a_conflict() -> FolderNeedsYou {
    FolderNeedsYou::Conflict { request: 8015 }
}

// ---------------------------------------------------------------------------------------------
// R-030: the first matching rule wins.

#[test]
fn the_first_matching_rule_wins_in_section_2_2s_order() {
    // A folder on its base whose first reading has not ended: rule 0 before rule 2.
    let not_read = Facts {
        reading: None,
        ..read(Some(proposed()), vec![])
    };
    assert_eq!(state(&not_read), FolderState::NotRead);

    // A gone registration whose branch is on its base: rule 1b before rule 2, never Finished.
    let gone = Facts {
        gone: true,
        ..read(Some(proposed()), vec![])
    };
    assert_eq!(state(&gone), FolderState::Unfinished);

    // A finished folder an open chat holds: the sweep answers Finished(Held) by the chat's
    // title (D28.6, D28.14), never Proposed and never Due.
    let held_finished = read(Some(held_by("Fix it")), vec![]);
    assert_eq!(
        state(&held_finished),
        FolderState::Finished(held_by("Fix it"))
    );
    // A hold the sweep could not name a chat for (who is open is not known) keeps it: it is
    // not Finished at all (D28.14).
    let not_known = read(
        Some(proposed()),
        vec![held("purlis does not know yet which chats are open")],
    );
    assert_eq!(state(&not_known), FolderState::Unfinished);

    // A finished folder whose task still runs: Unfinished in phase 1 (Working is F1's).
    let task_runs = read(
        Some(proposed()),
        vec![Kept::Task("its task 'Fix it' has not ended".to_owned())],
    );
    assert_eq!(state(&task_runs), FolderState::Unfinished);

    // A marked folder whose commits reached its base is never Finished (rule 1 before rule 2).
    let marked = Facts {
        mark: Some(a_mark()),
        ..read(Some(proposed()), vec![])
    };
    assert_eq!(state(&marked), FolderState::Unfinished);

    // A finished folder with a failed check is Finished: rule 2 drops the needs-you facts.
    let finished_conflict = Facts {
        needs_you: vec![a_conflict()],
        ..read(Some(proposed()), vec![])
    };
    assert_eq!(state(&finished_conflict), FolderState::Finished(proposed()));
}

// ---------------------------------------------------------------------------------------------
// R-541: the table of section 2.2.

/// Who turns a row of the table on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Asserted from this ticket on.
    One,
    /// Listed with the state phase 2's F1 gives it, and asserted from F1 on: F1 flips the row
    /// to `One` (map #7990, R-030's and R-541's later parts).
    F1,
}

struct Row {
    rule: &'static str,
    facts: Facts,
    /// The state the design's table gives it.
    then: FolderState,
    phase: Phase,
    /// What phase 1 answers for an F1 row: never Finished where F1 would not be.
    meanwhile: Option<FolderState>,
}

fn table() -> Vec<Row> {
    let set_aside = SetAsideNote {
        why: SetAsideWhy::ChangedAfterRemoval,
        path: "/trash/01J".to_owned(),
    };
    let one = |rule, facts, then| Row {
        rule,
        facts,
        then,
        phase: Phase::One,
        meanwhile: None,
    };
    let f1 = |rule, facts, then, meanwhile| Row {
        rule,
        facts,
        then,
        phase: Phase::F1,
        meanwhile: Some(meanwhile),
    };
    vec![
        one("0: not read yet", Facts::default(), FolderState::NotRead),
        one(
            "0 over 2: not read yet though its reading would be finished",
            Facts {
                reading: None,
                gone: true,
                mark: Some(a_mark()),
                needs_you: vec![a_conflict()],
                ..Facts::default()
            },
            FolderState::NotRead,
        ),
        one(
            "1a: set aside on an open mark",
            Facts {
                mark: Some(Marked {
                    by_you: false,
                    set_aside: Some(set_aside.clone()),
                }),
                ..read(Some(proposed()), vec![])
            },
            FolderState::Finished(Removal::SetAside {
                why: set_aside.why.clone(),
                path: set_aside.path.clone(),
            }),
        ),
        f1(
            "1: removing, by the person",
            Facts {
                mark: Some(Marked {
                    by_you: true,
                    set_aside: None,
                }),
                ..read(Some(proposed()), vec![])
            },
            FolderState::Removing { by_you: true },
            FolderState::Unfinished,
        ),
        f1(
            "1b over 2: gone ahead of a finished reading",
            Facts {
                gone: true,
                ..read(Some(proposed()), vec![])
            },
            FolderState::Gone,
            FolderState::Unfinished,
        ),
        one(
            "2: finished, proposed",
            read(Some(Removal::Proposed(Because::Listed)), vec![]),
            FolderState::Finished(Removal::Proposed(Because::Listed)),
        ),
        one(
            "2: finished, proposed because it is turned off",
            read(
                Some(Removal::Proposed(Because::TurnedOff { by: Source::Local })),
                vec![],
            ),
            FolderState::Finished(Removal::Proposed(Because::TurnedOff { by: Source::Local })),
        ),
        one(
            "2: finished and held, never due",
            read(Some(held_by("Fix it")), vec![]),
            FolderState::Finished(held_by("Fix it")),
        ),
        one(
            "6: unfinished, a hold no chat is named for though finished",
            read(Some(Removal::Due), vec![held("an open chat has no id")]),
            FolderState::Unfinished,
        ),
        one(
            "2 over 3: finished drops a needs-you fact",
            Facts {
                needs_you: vec![a_conflict()],
                ..read(Some(proposed()), vec![])
            },
            FolderState::Finished(proposed()),
        ),
        f1(
            "3: needs you",
            Facts {
                needs_you: vec![a_conflict()],
                ..read(None, vec![Kept::Not(NotFinished::Ahead)])
            },
            FolderState::NeedsYou(vec![a_conflict()]),
            FolderState::Unfinished,
        ),
        f1(
            "3 over 4: needs you though its task runs",
            Facts {
                needs_you: vec![a_conflict()],
                ..read(
                    None,
                    vec![Kept::Task("its task 'Fix it' has not ended".to_owned())],
                )
            },
            FolderState::NeedsYou(vec![a_conflict()]),
            FolderState::Unfinished,
        ),
        f1(
            "4: working, its task runs",
            read(
                None,
                vec![Kept::Task("its task 'Fix it' has not ended".to_owned())],
            ),
            FolderState::Working,
            FolderState::Unfinished,
        ),
        f1(
            "4: working, held and not finished",
            read(None, vec![held("“Fix it” holds it")]),
            FolderState::Working,
            FolderState::Unfinished,
        ),
        // Rule 5's facts (on a branch, no open request, untouched seven days) are F1's to add:
        // phase 1 has no fact for it, so its row reads as rule 6 does.
        f1(
            "5: dormant (its facts are F1's)",
            read(None, vec![Kept::Not(NotFinished::Ahead)]),
            FolderState::Dormant { has_folder: true },
            FolderState::Unfinished,
        ),
        one(
            "6: unfinished, commits ahead",
            read(None, vec![Kept::Not(NotFinished::Ahead)]),
            FolderState::Unfinished,
        ),
        one(
            "6: unfinished, locked though finished",
            read(Some(proposed()), vec![Kept::Locked]),
            FolderState::Unfinished,
        ),
        one(
            "6: unfinished, linked into though finished",
            read(
                Some(proposed()),
                vec![Kept::Linked(vec!["api · next".to_owned()])],
            ),
            FolderState::Unfinished,
        ),
        one(
            "6: unfinished, a gone registration",
            Facts {
                gone: true,
                ..read(
                    None,
                    vec![Kept::Not(NotFinished::Unread("gone".to_owned()))],
                )
            },
            FolderState::Unfinished,
        ),
        one(
            "6: unfinished, a finished folder whose task runs",
            read(
                Some(proposed()),
                vec![Kept::Task("its task 'Fix it' has not ended".to_owned())],
            ),
            FolderState::Unfinished,
        ),
    ]
}

#[test]
fn states_follow_the_table() {
    let rows = table();
    for rule in ["0", "1a", "1", "1b", "2", "3", "4", "5", "6"] {
        assert!(
            rows.iter()
                .any(|row| row.rule.split(':').next() == Some(rule)
                    || row.rule.starts_with(&format!("{rule} over"))),
            "the table has a row for rule {rule}"
        );
    }
    for row in rows {
        match row.phase {
            Phase::One => assert_eq!(state(&row.facts), row.then, "{}", row.rule),
            Phase::F1 => assert_eq!(
                Some(state(&row.facts)),
                row.meanwhile,
                "{} (F1's row, as phase 1 answers it)",
                row.rule
            ),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// R-030, property-style: total and exclusive over every answer the sweep gives.

fn every_because() -> Vec<Because> {
    vec![
        Because::NotChosenYet,
        Because::Listed,
        Because::TurnedOff { by: Source::Shared },
        Because::AnotherWindowSweeps,
        Because::NoDataFolder,
        Because::SettingsUnreadable,
        Because::SettingUnsaved("disk full".to_owned()),
        Because::StateUnwritable("read-only".to_owned()),
        Because::DiskFull,
        Because::NewerVersion,
    ]
}

fn every_removal() -> Vec<Removal> {
    let mut each: Vec<Removal> = every_because().into_iter().map(Removal::Proposed).collect();
    each.extend([
        Removal::Due,
        Removal::NotWorkedIn { restored: true },
        Removal::Young {
            until: at(60),
            restored: false,
        },
        Removal::Held {
            by: "a chat".to_owned(),
        },
        Removal::OtherDisk,
        Removal::Retrying(2),
        Removal::Failed(FailWhy::GitBusy),
        Removal::SetAside {
            why: SetAsideWhy::Unexpected,
            path: "/trash/x".to_owned(),
        },
    ]);
    each
}

fn every_kept() -> Vec<Kept> {
    vec![
        Kept::Task("its task 'Fix it' has not ended".to_owned()),
        held("an open chat stands in it"),
        Kept::Not(NotFinished::Unread("git would not say".to_owned())),
        Kept::Not(NotFinished::Uncommitted(vec!["a.md".to_owned()])),
        Kept::Not(NotFinished::Ahead),
        Kept::Not(NotFinished::AheadUnasked("offline".to_owned())),
        Kept::Not(NotFinished::ClosedNotOnOrigin(12)),
        Kept::Not(NotFinished::Ignored(vec![".env".to_owned()])),
        Kept::Not(NotFinished::LinkedInto(vec!["api · next".to_owned()])),
        Kept::Not(NotFinished::Several(vec![NotFinished::Ahead])),
        Kept::Linked(vec!["api · next".to_owned()]),
        Kept::Locked,
    ]
}

/// Phase 1's rules as predicates, in their order, each with the state it gives: the first
/// that holds is the answer.
fn phase_one_rules(facts: &Facts) -> Vec<(bool, FolderState)> {
    let reading = facts.reading.as_ref();
    let kept_by_nothing = reading.is_some_and(|r| r.kept.is_empty());
    let finished = reading.and_then(|r| r.finished.clone());
    let finished_state = match &finished {
        Some(removal) => FolderState::Finished(removal.clone()),
        None => FolderState::Unfinished,
    };
    vec![
        (reading.is_none(), FolderState::NotRead),
        (facts.mark.is_some(), FolderState::Unfinished),
        (facts.gone, FolderState::Unfinished),
        (finished.is_some() && kept_by_nothing, finished_state),
        (true, FolderState::Unfinished),
    ]
}

fn assert_one_state(facts: &Facts) {
    let got = state(facts);
    let first = phase_one_rules(facts)
        .into_iter()
        .find(|(holds, _)| *holds)
        .map(|(_, then)| then)
        .expect("rule 6 always holds");
    assert_eq!(got, first, "{facts:?}");
    match &got {
        FolderState::NotRead => assert!(facts.reading.is_none(), "{facts:?}"),
        FolderState::Unfinished => {}
        FolderState::Finished(removal) => {
            let reading = facts.reading.as_ref().expect("a finished folder was read");
            assert!(!facts.gone && facts.mark.is_none(), "{facts:?}");
            assert!(reading.finished.is_some(), "{facts:?}");
            assert!(reading.kept.is_empty(), "nothing else keeps it: {facts:?}");
            if matches!(reading.finished, Some(Removal::Held { .. })) {
                assert!(
                    matches!(removal, Removal::Held { .. }),
                    "never due: {facts:?}"
                );
            }
        }
        other => panic!("phase 1 answers only NotRead, Finished or Unfinished: {other:?}"),
    }
    if facts.reading.is_none() {
        assert_eq!(got, FolderState::NotRead);
    }
}

#[test]
fn every_swept_and_kept_answer_puts_a_folder_in_exactly_one_state() {
    let mut answers: Vec<Result<Removal, Kept>> = every_removal().into_iter().map(Ok).collect();
    answers.extend(every_kept().into_iter().map(Err));
    let mut seen = 0;
    for answer in &answers {
        for gone in [false, true] {
            for mark in [None, Some(a_mark())] {
                for needs_you in [vec![], vec![a_conflict()]] {
                    let facts = Facts {
                        reading: Some(Reading::from(answer.clone())),
                        gone,
                        mark: mark.clone(),
                        needs_you,
                        ..Facts::default()
                    };
                    assert_one_state(&facts);
                    // The sweep's own answer, where nothing else is known, is its state.
                    if !gone && mark.is_none() {
                        let want = match answer {
                            Ok(removal) => FolderState::Finished(removal.clone()),
                            Err(_) => FolderState::Unfinished,
                        };
                        assert_eq!(state(&facts), want, "{answer:?}");
                    }
                    seen += 1;
                }
            }
        }
    }
    assert_eq!(seen, answers.len() * 8);
}

#[test]
fn every_pair_of_kept_reasons_over_every_removal_is_one_state() {
    let kept = every_kept();
    for finished in every_removal().into_iter().map(Some).chain([None]) {
        for a in &kept {
            for b in &kept {
                for k in [vec![], vec![a.clone()], vec![a.clone(), b.clone()]] {
                    let facts = read(finished.clone(), k);
                    assert_one_state(&facts);
                }
            }
        }
    }
}

#[test]
fn a_swept_answer_reads_as_the_folder_s_reading() {
    let swept = Swept::of_readings(vec![
        (folder("api", "done"), Ok(proposed())),
        (folder("api", "busy"), Err(Kept::Locked)),
    ]);
    assert_eq!(
        Reading::from(Ok(swept.proposed[0].1.clone())),
        Reading {
            finished: Some(proposed()),
            kept: vec![],
        }
    );
    assert_eq!(
        Reading::from(Err(swept.kept[0].1.clone())),
        Reading {
            finished: None,
            kept: vec![Kept::Locked],
        }
    );
}

fn any_kept() -> impl Strategy<Value = Kept> {
    proptest::sample::select(every_kept())
}

fn any_removal() -> impl Strategy<Value = Removal> {
    proptest::sample::select(every_removal())
}

proptest! {
    #[test]
    fn any_facts_put_a_folder_in_exactly_one_state(
        read_yet in any::<bool>(),
        finished in proptest::option::of(any_removal()),
        kept in proptest::collection::vec(any_kept(), 0..6),
        gone in any::<bool>(),
        marked in any::<bool>(),
        needs in any::<bool>(),
    ) {
        let facts = Facts {
            reading: read_yet.then_some(Reading { finished, kept }),
            gone,
            mark: marked.then(a_mark),
            needs_you: if needs { vec![a_conflict()] } else { vec![] },
            ..Facts::default()
        };
        assert_one_state(&facts);
    }
}

// ---------------------------------------------------------------------------------------------
// R-035: rule 2's sub-status, each from its facts.

/// Which sub-status `removal` is, by name: so the table below is seen to name every one.
fn sub_status(removal: &Removal) -> &'static str {
    match removal {
        Removal::Due => "Due",
        Removal::Proposed(_) => "Proposed",
        Removal::NotWorkedIn { .. } => "NotWorkedIn",
        Removal::Young { .. } => "Young",
        Removal::Held { .. } => "Held",
        Removal::OtherDisk => "OtherDisk",
        Removal::Retrying(_) => "Retrying",
        Removal::Failed(_) => "Failed",
        Removal::SetAside { .. } => "SetAside",
    }
}

#[test]
fn each_finished_sub_status_is_reached_from_its_facts() {
    let due = || read(Some(Removal::Due), vec![]);
    let set_aside = SetAsideNote {
        why: SetAsideWhy::CouldNotDelete(FailWhy::InUse),
        path: "/trash/01J".to_owned(),
    };
    let rows: Vec<(&str, Facts, Removal)> = vec![
        ("the sweep finds it due", due(), Removal::Due),
        (
            "the sweep proposes it",
            read(Some(Removal::Proposed(Because::Listed)), vec![]),
            Removal::Proposed(Because::Listed),
        ),
        (
            "restored, and nobody has worked in it since",
            Facts {
                young: Some(Young {
                    worked_in: false,
                    until: at(86_400),
                    restored: true,
                }),
                ..due()
            },
            Removal::NotWorkedIn { restored: true },
        ),
        (
            "cut within the grace, and worked in",
            Facts {
                young: Some(Young {
                    worked_in: true,
                    until: at(86_400),
                    restored: false,
                }),
                ..due()
            },
            Removal::Young {
                until: at(86_400),
                restored: false,
            },
        ),
        (
            "an open chat holds it",
            read(Some(held_by("Fix the login form")), vec![]),
            held_by("Fix the login form"),
        ),
        (
            "no trash place on its disk",
            Facts {
                other_disk: true,
                ..due()
            },
            Removal::OtherDisk,
        ),
        (
            "its removal failed, and the sweep tries again",
            Facts {
                failures: Some(Failures {
                    count: 2,
                    last: FailWhy::GitBusy,
                    retrying: true,
                }),
                ..due()
            },
            Removal::Retrying(2),
        ),
        (
            "its removal failed, and the sweep has stopped",
            Facts {
                failures: Some(Failures {
                    count: 3,
                    last: FailWhy::DiskFull,
                    retrying: false,
                }),
                ..due()
            },
            Removal::Failed(FailWhy::DiskFull),
        ),
        (
            "its mark set it aside",
            Facts {
                mark: Some(Marked {
                    by_you: false,
                    set_aside: Some(set_aside.clone()),
                }),
                ..due()
            },
            Removal::SetAside {
                why: set_aside.why.clone(),
                path: set_aside.path.clone(),
            },
        ),
    ];
    let mut named: Vec<&str> = rows.iter().map(|(_, _, then)| sub_status(then)).collect();
    named.sort_unstable();
    named.dedup();
    assert_eq!(named.len(), 9, "every sub-status has its row: {named:?}");
    for (what, facts, then) in rows {
        assert_eq!(state(&facts), FolderState::Finished(then), "{what}");
    }
}

#[test]
fn a_folder_with_an_unread_link_is_not_finished() {
    // `linked` read and empty is part of rule 2: where the links could not be read, any other
    // folder may link into it, so it is not finished, whatever else its facts say.
    let unread = Kept::Not(NotFinished::Unread(crate::finished::unread_links(&[
        "api · next".to_owned(),
    ])));
    for finished in [Removal::Due, proposed(), held_by("Fix it")] {
        let facts = read(Some(finished.clone()), vec![unread.clone()]);
        assert_eq!(state(&facts), FolderState::Unfinished, "{finished:?}");
    }
    let linked = read(
        Some(Removal::Due),
        vec![Kept::Linked(vec!["api · next".to_owned()])],
    );
    assert_eq!(state(&linked), FolderState::Unfinished);
}

// ---------------------------------------------------------------------------------------------
// R-036: a held finished folder never goes.

#[test]
fn a_held_finished_folder_is_never_due_or_listed_and_counts_as_held() {
    // Held whatever else its facts say: none of them lets it fall through to what would go.
    let held = read(Some(held_by("Fix it")), vec![]);
    let with_every_other_fact = Facts {
        young: Some(Young {
            worked_in: true,
            until: at(60),
            restored: false,
        }),
        other_disk: true,
        failures: Some(Failures {
            count: 1,
            last: FailWhy::GitBusy,
            retrying: true,
        }),
        ..held.clone()
    };
    for facts in [&held, &with_every_other_fact] {
        let got = state(facts);
        assert_eq!(got, FolderState::Finished(held_by("Fix it")), "{facts:?}");
        let FolderState::Finished(removal) = got else {
            unreachable!()
        };
        assert_ne!(removal, Removal::Due);
        assert!(!removal.goes_now(), "never in can_go_finished or Remove N");
    }

    let rows = [
        a_row("api", 0, state(&held)),
        a_row("api", 1, FolderState::Finished(Removal::Due)),
    ];
    let (counts, _) = tally(&rows, &|_| false);
    assert_eq!(counts.finished_held, 1);
    assert_eq!(counts.finished_can_go, 1);
    assert_eq!(counts.finished, 2);
}

#[test]
fn only_a_folder_that_may_go_now_goes_now() {
    for (removal, goes) in [
        (Removal::Due, true),
        (proposed(), true),
        (held_by("Fix it"), false),
        (Removal::NotWorkedIn { restored: true }, false),
        (
            Removal::Young {
                until: at(60),
                restored: true,
            },
            false,
        ),
        (
            Removal::SetAside {
                why: SetAsideWhy::Unexpected,
                path: "/trash/x".to_owned(),
            },
            false,
        ),
        (Removal::NotWorkedIn { restored: false }, true),
        (
            Removal::Young {
                until: at(60),
                restored: false,
            },
            true,
        ),
        (Removal::OtherDisk, true),
        (Removal::Retrying(1), true),
        (Removal::Failed(FailWhy::GitBusy), true),
    ] {
        assert_eq!(removal.goes_now(), goes, "{removal:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// R-031: a folder not read yet adds nothing.

fn folder(repo: &str, piece: &str) -> Folder {
    Folder {
        ws: "smart-ide".to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    }
}

fn a_row(repo: &str, n: usize, state: FolderState) -> FolderRow {
    let branch = format!("fix-{n}");
    FolderRow {
        id: row_id(RowKind::Branch, repo, Some(&branch), None).unwrap_or_default(),
        kind: RowKind::Branch,
        repo: repo.to_owned(),
        piece: Some(format!("{branch}-{n:08x}")),
        branch: Some(branch.clone()),
        path: Some(format!("/plane/.worktrees/{repo}/{branch}")),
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
        words: RowWords {
            name: branch,
            clamp: 1,
            ..RowWords::default()
        },
        working: None,
    }
}

#[test]
fn a_folder_not_read_yet_is_left_out_of_counts_and_totals() {
    let rows: Vec<FolderRow> = (0..133)
        .map(|n| {
            let state = match n {
                0..10 => FolderState::Finished(proposed()),
                10..15 => FolderState::Finished(Removal::Held {
                    by: "a chat".to_owned(),
                }),
                15..40 => FolderState::Unfinished,
                _ => FolderState::NotRead,
            };
            a_row("purlis", n, state)
        })
        .collect();
    let (counts, totals) = tally(&rows, &|_| false);
    assert_eq!(
        counts,
        Counts {
            finished: 15,
            finished_can_go: 10,
            finished_held: 5,
            unfinished: 25,
            ..Counts::default()
        }
    );
    assert_eq!(totals.folders, 40, "only the 40 read rows are counted");
    assert_eq!(
        totals.unmeasured, 40,
        "a row not read yet is not an unmeasured one"
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r.state == FolderState::NotRead)
            .count(),
        93
    );
}

// ---------------------------------------------------------------------------------------------
// R-290: row identity.

#[test]
fn a_branch_rows_id_is_stable_while_its_folder_comes_and_goes() {
    let before = row_id(RowKind::Branch, "purlis", Some("fix-it"), Some("fix-it-a"));
    let put_away = row_id(RowKind::BranchOnly, "purlis", Some("fix-it"), None);
    let cut_again = row_id(RowKind::Branch, "purlis", Some("fix-it"), Some("fix-it-b"));
    assert!(before.is_some());
    assert_eq!(before, put_away, "Put away keeps the row's id");
    assert_eq!(before, cut_again, "a new folder on the branch keeps it too");

    let detached_a = row_id(RowKind::Detached, "purlis", None, Some("a"));
    let detached_b = row_id(RowKind::Detached, "purlis", None, Some("b"));
    assert!(detached_a.is_some());
    assert_ne!(
        detached_a, detached_b,
        "a detached row's id follows its piece"
    );
    assert_eq!(
        detached_a,
        row_id(RowKind::Detached, "purlis", None, Some("a"))
    );

    // Nothing two different rows could share.
    assert_ne!(
        row_id(RowKind::Branch, "a", Some("b/c"), None),
        row_id(RowKind::Branch, "a/b", Some("c"), None)
    );
    assert_ne!(
        row_id(RowKind::Branch, "purlis", Some("a"), None),
        row_id(RowKind::Detached, "purlis", None, Some("a"))
    );
    assert_ne!(
        row_id(RowKind::Branch, "api", Some("x"), None),
        row_id(RowKind::Branch, "web", Some("x"), None)
    );
    // A row without what its kind is keyed by has no id.
    assert_eq!(row_id(RowKind::Branch, "purlis", None, Some("a")), None);
    assert_eq!(row_id(RowKind::Detached, "purlis", Some("a"), None), None);

    // Exactly three kinds: no `Own`, no `Workspace`.
    let kinds = [RowKind::Branch, RowKind::Detached, RowKind::BranchOnly];
    for kind in kinds {
        match kind {
            RowKind::Branch | RowKind::Detached | RowKind::BranchOnly => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// R-291: the reading state.

#[test]
fn reading_counts_done_of_until_every_first_reading_ends() {
    let folders: Vec<Folder> = (0..133)
        .map(|n| folder("purlis", &format!("p{n}")))
        .collect();
    let mut readings = FirstReadings::of(folders.clone(), at(-1));
    assert_eq!(readings.state(), ReadState::Reading { done: 0, of: 133 });
    for (n, one) in folders.iter().enumerate().take(40) {
        readings.ended(one, at(i64::try_from(n).expect("small")));
    }
    assert_eq!(readings.state(), ReadState::Reading { done: 40, of: 133 });
    assert!(readings.has_ended(&folders[39]) && !readings.has_ended(&folders[40]));
    // A reading reported twice counts once; one of a folder not listed counts not at all.
    readings.ended(&folders[0], at(500));
    readings.ended(&folder("web", "elsewhere"), at(501));
    assert_eq!(readings.state(), ReadState::Reading { done: 40, of: 133 });
    for (n, one) in folders.iter().enumerate().skip(40) {
        readings.ended(one, at(1000 + i64::try_from(n).expect("small")));
    }
    assert_eq!(readings.state(), ReadState::Read { at: at(1132) });
    // A workspace with no folders has nothing to wait for: it is read when it is listed.
    assert_eq!(
        FirstReadings::of(Vec::new(), at(7)).state(),
        ReadState::Read { at: at(7) }
    );
}

#[test]
fn no_reason_is_named_not_read_yet() {
    let source = include_str!("../reposmodel.rs");
    let reasons = source
        .split_once("pub enum ReasonKind {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(body, _)| body)
        .expect("ReasonKind is defined");
    assert!(reasons.contains("Uncommitted"), "the enum's body is read");
    assert!(
        !reasons.contains("NotReadYet"),
        "a folder not read yet is FolderState::NotRead"
    );
}

// ---------------------------------------------------------------------------------------------
// R-283, R-284: serde snapshots.

/// Compares `value`, serialized, with the snapshot at `at` (from this crate's folder);
/// `REPOSMODEL_SNAPSHOT_BLESS=1` writes it again, and its diff is read before it is committed.
fn assert_snapshot(at: &str, value: &impl Serialize) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(at);
    let mut now = serde_json::to_string_pretty(value).expect("the model serializes");
    now.push('\n');
    if std::env::var_os("REPOSMODEL_SNAPSHOT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(&path, &now).expect("the snapshot is written");
        return;
    }
    let was = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        was == now,
        "{} differs from what the model serializes as; when the change is meant, run \
         REPOSMODEL_SNAPSHOT_BLESS=1 cargo test -p purlis-core --lib reposmodel and read its diff",
        path.display()
    );
}

fn every_folder_state() -> Vec<FolderState> {
    vec![
        FolderState::NotRead,
        FolderState::NeedsYou(vec![
            FolderNeedsYou::Conflict { request: 8015 },
            FolderNeedsYou::CheckFailed {
                request: 8016,
                check: "rust".to_owned(),
                at: at(0),
            },
            FolderNeedsYou::BehindDirty {
                behind: 3,
                changed: 2,
            },
            FolderNeedsYou::Unwired {
                layer: "skills".to_owned(),
            },
            FolderNeedsYou::MergeWaiting { request: 8017 },
        ]),
        FolderState::Working,
        FolderState::Unfinished,
        FolderState::Finished(Removal::Due),
        FolderState::Finished(Removal::Proposed(Because::TurnedOff { by: Source::Local })),
        FolderState::Finished(Removal::Proposed(Because::SettingUnsaved(
            "full".to_owned(),
        ))),
        FolderState::Finished(Removal::NotWorkedIn { restored: true }),
        FolderState::Finished(Removal::Young {
            until: at(86_400),
            restored: false,
        }),
        FolderState::Finished(Removal::Held {
            by: "Fix the merge queue".to_owned(),
        }),
        FolderState::Finished(Removal::OtherDisk),
        FolderState::Finished(Removal::Retrying(2)),
        FolderState::Finished(Removal::Failed(FailWhy::NoPermission("/x".to_owned()))),
        FolderState::Finished(Removal::SetAside {
            why: SetAsideWhy::CouldNotFinish(FailWhy::DiskFull),
            path: "/trash/01J".to_owned(),
        }),
        FolderState::Removing { by_you: true },
        FolderState::Dormant { has_folder: false },
        FolderState::Gone,
    ]
}

#[test]
fn every_folder_state_and_busy_variant_serializes_as_its_snapshot() {
    let busy = [
        Busy::Restoring,
        Busy::Clearing,
        Busy::Forgetting,
        Busy::PuttingBack,
        Busy::Cutting,
        Busy::Cloning,
        Busy::Starting,
    ];
    let mut rows: Vec<FolderRow> = every_folder_state()
        .into_iter()
        .enumerate()
        .map(|(n, state)| a_row("purlis", n, state))
        .collect();
    rows.extend(busy.into_iter().enumerate().map(|(n, busy)| FolderRow {
        busy: Some(busy),
        ..a_row("web", n, FolderState::Unfinished)
    }));
    // One row with every field filled, so each type it names is in the snapshot.
    let full = FolderRow {
        kind: RowKind::Detached,
        id: row_id(RowKind::Detached, "web", None, Some("probe-1a2b")).unwrap_or_default(),
        branch: None,
        piece: Some("probe-1a2b".to_owned()),
        path: Some("/plane/.worktrees/web/probe-1a2b".to_owned()),
        title: Some("Probe the cache".to_owned()),
        reasons: vec![Reason {
            kind: ReasonKind::Uncommitted,
            in_window: "Has uncommitted changes (`a.md`). Commit or discard them.".to_owned(),
            next_step: None,
            act: Some(Act::Offer("commit".to_owned())),
        }],
        size: Size::Known {
            total: 1.4 * GB,
            build_outputs: 0.9 * GB,
            measured_at: at(10),
            stale: false,
        },
        untouched_since: Some(at(-86_400)),
        owner: Some(RowOwner::Request(8015)),
        last_commit: Some(Commit {
            sha: "9f31e19d".to_owned(),
            subject: "Retry once".to_owned(),
            at: at(-3_600),
        }),
        request: Some(RequestRef {
            number: 8015,
            open: true,
        }),
        ahead: Some(2),
        behind: Some(3),
        changed: Some(1),
        settling: Some(at(30)),
        words: RowWords {
            name: "Probe the cache".to_owned(),
            short: Some("Held by “Probe”".to_owned()),
            second: Some("Has uncommitted changes.".to_owned()),
            clamp: 2,
            trail: Some("3 behind".to_owned()),
            act: Some(Act::StartAnyway { task: 12 }),
            tip: vec!["↑2 ↓3 on main".to_owned()],
        },
        working: Some(WorkingKind::Idle { dormant_in_days: 4 }),
        ..a_row("web", 99, FolderState::Unfinished)
    };
    rows.push(full);
    // The window's typed fixture is held to this file (`reposModel.bindings.test.ts`), so it
    // lives beside it.
    assert_snapshot("../../app/src/reposModel.rows.json", &rows);
}

/// The fixture model of R-569: 168 folders, 253 GB, in two repos.
fn the_fixture_model() -> ReposModel {
    let states = every_folder_state();
    let mut repos = Vec::new();
    let mut all = Vec::new();
    for (repo, folders) in [("purlis", 120), ("web", 48)] {
        let mut rows = Vec::new();
        for n in 0..folders {
            let mut row = a_row(repo, n, states[n % states.len()].clone());
            row.size = Size::Known {
                total: 253.0 * GB / 168.0,
                build_outputs: GB,
                measured_at: at(0),
                stale: false,
            };
            rows.push(row);
        }
        let (_, subtotal) = tally(&rows, &|_| false);
        all.extend(rows.iter().cloned());
        repos.push(RepoFolders {
            repo: repo.to_owned(),
            clone: CloneState::Cloned,
            subtotal,
            head: Some(RepoHead {
                branch: "main".to_owned(),
                on_default: true,
                ahead: 0,
                behind: 1,
                checks: Checks::Passing,
                uncommitted: 0,
                forge: ForgeState::Ok,
                facts: vec![("Owner".to_owned(), "core".to_owned())],
            }),
            folders: rows,
        });
    }
    let (counts, mut totals) = tally(&all, &|_| false);
    totals.bytes = Some(253.0 * GB);
    ReposModel {
        workspaces: vec![WorkspaceRepos {
            workspace: "smart-ide".to_owned(),
            read: ReadState::Read { at: at(5) },
            totals,
            counts,
            repos,
            removed: vec![RemovedEntry {
                id: "01JD0000000000000000000000".to_owned(),
                at: at(-600),
                repo: "purlis".to_owned(),
                title: Some("Fix the merge queue retry".to_owned()),
                branch_name: "fix-merge-queue".to_owned(),
                last_commit: Commit {
                    sha: "9f31e19d".to_owned(),
                    subject: "Retry once".to_owned(),
                    at: at(-7_200),
                },
                name: "Fix the merge queue retry".to_owned(),
                why_said: "Its pull request #8015 merged.".to_owned(),
                freed: Some(1.4 * GB),
                why: RemovedWhy::PrMerged {
                    number: 8015,
                    forge: "github".to_owned(),
                },
                branch: BranchFate::Deleted,
                tip_moved: false,
                restore: RemovedRestore::Can,
                set_aside: None,
                busy: None,
            }],
            earlier: 3,
            notices: vec![DiskNotice {
                mount: "/".to_owned(),
            }],
        }],
        disks: vec![Disk {
            mount: "/".to_owned(),
            free_bytes: 41.0 * GB,
            size_bytes: 500.0 * GB,
            read_at: at(0),
            pressure: Pressure::On {
                threshold: 50.0 * GB,
            },
            waiting_for_disk: vec![WaitingTask {
                number: 12,
                title: "Probe the cache".to_owned(),
            }],
        }],
        proposal: Some(Proposal {
            because: Because::NotChosenYet,
            folders: 24,
            bytes: Some(41.0 * GB),
            workspaces: 1,
            branches_left_behind: 2,
            still_checking: 0,
        }),
        merge_watch: MergeWatchState::Ok { read_at: at(0) },
        generation: 7,
        view_is_mounted: false,
    }
}

#[test]
fn the_repos_model_serializes_as_its_snapshot() {
    let model = the_fixture_model();
    let ws = &model.workspaces[0];
    assert_eq!(ws.repos.len(), 2);
    let rows: usize = ws.repos.iter().map(|r| r.folders.len()).sum();
    assert_eq!(rows, 168);
    // Each repo's first row and every seventeenth after it is not read yet: eight of the 120
    // and three of the 48, left out of the totals.
    assert_eq!(every_folder_state().len(), 17);
    assert_eq!(ws.totals.folders, 157);
    assert_snapshot("src/reposmodel/snapshots/model.json", &model);
}

// ---------------------------------------------------------------------------------------------
// D2 (#8162): sizes in the model, R-579, R-292, R-296.

/// A known size of `total` and `outputs` bytes, measured at 0.
fn known(total: f64, outputs: f64) -> Size {
    Size::Known {
        total,
        build_outputs: outputs,
        measured_at: at(0),
        stale: false,
    }
}

#[test]
fn each_size_variant_serializes_as_its_snapshot() {
    let each = [
        (Size::NoFolder, r#"{"kind":"no_folder"}"#),
        (Size::NotMeasured, r#"{"kind":"not_measured"}"#),
        (Size::Failed, r#"{"kind":"failed"}"#),
        (
            Size::Known {
                total: 2_500_000_000.0,
                build_outputs: 1_500_000_000.0,
                measured_at: at(0),
                stale: true,
            },
            r#"{"kind":"known","total":2500000000.0,"build_outputs":1500000000.0,"measured_at":"2025-11-24T16:00:00Z","stale":true}"#,
        ),
    ];
    for (size, snapshot) in each {
        assert_eq!(serde_json::to_string(&size).unwrap(), snapshot);
    }
}

#[test]
fn a_size_is_read_from_its_kept_figures() {
    use crate::measure::sizes::FolderSizes;
    let kept = |total, build_outputs| FolderSizes {
        total,
        build_outputs,
        measured_at: 1_764_000_000_000,
        dirty: false,
    };
    assert_eq!(Size::of(None, false), Size::NotMeasured, "never measured");
    assert_eq!(
        Size::of(Some(&kept(Some(2048), Some(1024))), false),
        Size::Known {
            total: 2048.0,
            build_outputs: 1024.0,
            measured_at: at(0),
            stale: false,
        }
    );
    assert_eq!(
        Size::of(Some(&kept(None, Some(0))), false),
        Size::Failed,
        "a measure whose root figure did not come"
    );
    assert_eq!(
        Size::of(Some(&kept(Some(2048), None)), false),
        Size::Failed,
        "a measure whose outputs' figure did not come"
    );
    assert_eq!(
        Size::of(Some(&kept(None, None)), true),
        Size::NotMeasured,
        "a relaunch's kept failure is not this run's"
    );
}

/// Rows of one fixture, each by its piece: a due folder, a held one, a restored one not worked
/// in since, an unfinished one with build outputs, one a chat is mid-turn in with build
/// outputs, a gone one and one not read yet.
fn a_fixture_of_sizes() -> Vec<FolderRow> {
    let row = |n, state, size| {
        let mut row = a_row("purlis", n, state);
        row.size = size;
        row
    };
    vec![
        row(
            0,
            FolderState::Finished(Removal::Due),
            known(10.0 * GB, 4.0 * GB),
        ),
        row(
            1,
            FolderState::Finished(Removal::Held {
                by: "Fix it".to_owned(),
            }),
            known(20.0 * GB, 8.0 * GB),
        ),
        row(
            2,
            FolderState::Finished(Removal::NotWorkedIn { restored: true }),
            known(40.0 * GB, 16.0 * GB),
        ),
        row(3, FolderState::Unfinished, known(80.0 * GB, 32.0 * GB)),
        row(4, FolderState::Working, known(160.0 * GB, 64.0 * GB)),
        row(5, FolderState::Gone, Size::NoFolder),
        row(6, FolderState::NotRead, Size::NotMeasured),
    ]
}

/// [`a_fixture_of_sizes`] once every first reading has ended: its row not read yet left out.
fn a_read_fixture_of_sizes() -> Vec<FolderRow> {
    let mut rows = a_fixture_of_sizes();
    rows.retain(|row| row.state != FolderState::NotRead);
    rows
}

/// Whether a chat is mid-turn in `row`: the fixture's fifth.
fn mid_turn_in_the_fifth(row: &FolderRow) -> bool {
    row.branch.as_deref() == Some("fix-4")
}

#[test]
fn each_can_go_figure_equals_its_definition() {
    let rows = a_read_fixture_of_sizes();
    let (_, totals) = tally(&rows, &mid_turn_in_the_fifth);
    // can_go_finished: every Finished folder whose Removal goes now, measured: the due one
    // alone. The held one (20) and the restored one (40) are out.
    assert_eq!(totals.can_go_finished, Some(10.0 * GB));
    // can_go_build_outputs: the build outputs of every other folder no chat is mid-turn in:
    // the held one's 8, the restored one's 16, the unfinished one's 32; not the mid-turn
    // one's 64, nor the gone one, nor the one not read yet.
    assert_eq!(totals.can_go_build_outputs, Some(56.0 * GB));
    assert_eq!(totals.can_go, Some(66.0 * GB), "their sum");
    assert_eq!(totals.bytes, Some(310.0 * GB), "every read row's total");
    assert_eq!(totals.unmeasured, 0, "the gone row has nothing to measure");
    assert_eq!(totals.folders, 6);
    assert_eq!(totals.dormant, None, "phase 4's E1");
    assert_eq!(totals.dormant_can_go, None, "phase 4's E2");
    assert_eq!(totals.dormant_can_go_count, 0);
}

#[test]
fn one_unmeasured_row_makes_can_go_unknown() {
    for (n, unmeasured) in [(0, Size::NotMeasured), (3, Size::Failed)] {
        let mut rows = a_read_fixture_of_sizes();
        rows[n].size = unmeasured.clone();
        let (_, totals) = tally(&rows, &mid_turn_in_the_fifth);
        assert_eq!(totals.unmeasured, 1, "{unmeasured:?}");
        assert_eq!(totals.can_go, None, "{unmeasured:?}");
        assert_eq!(totals.bytes, None, "{unmeasured:?}");
        if n == 0 {
            assert_eq!(totals.can_go_finished, None);
            assert_eq!(totals.can_go_build_outputs, Some(56.0 * GB));
        } else {
            assert_eq!(totals.can_go_finished, Some(10.0 * GB));
            assert_eq!(totals.can_go_build_outputs, None);
        }
    }
    // The mid-turn row unmeasured is in no can_go figure, but is still unmeasured.
    let mut rows = a_read_fixture_of_sizes();
    rows[4].size = Size::NotMeasured;
    let (_, totals) = tally(&rows, &mid_turn_in_the_fifth);
    assert_eq!(totals.unmeasured, 1);
    assert_eq!(totals.can_go, Some(66.0 * GB));
}

#[test]
fn a_failed_du_reads_failed_and_counts_unmeasured() {
    struct Failing;
    impl crate::measure::Measure for Failing {
        fn kb(&self, paths: &[std::path::PathBuf]) -> Vec<Option<u64>> {
            vec![None; paths.len()]
        }
    }
    let folder = std::path::Path::new("/plane/.worktrees/purlis/fix-0");
    let measured = crate::measure::folder(
        &Failing,
        folder,
        &[(folder.join("target"), crate::measure::Kind::Target)],
    );
    let size = Size::of(Some(&measured.sizes(1_764_000_000_000)), false);
    assert_eq!(size, Size::Failed);
    let mut rows = a_read_fixture_of_sizes();
    let (_, before) = tally(&rows, &mid_turn_in_the_fifth);
    rows[3].size = size;
    let (_, after) = tally(&rows, &mid_turn_in_the_fifth);
    assert_eq!(after.unmeasured, before.unmeasured + 1);
}

#[cfg(unix)]
#[test]
fn a_relaunch_keeps_its_figures_as_stale() {
    use crate::measure::sizes::Sizes;
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let measured = crate::measure::Measured {
        total_kb: Some(4),
        outputs: vec![(
            std::path::PathBuf::from("/f/target"),
            crate::measure::Kind::Target,
            Some(2),
        )],
    };
    let mut sizes = Sizes::load(data.path(), project.path());
    sizes.set(folder("purlis", "fix"), measured.sizes(1_764_000_000_000));
    sizes.save().unwrap();

    let relaunched = Sizes::load(data.path(), project.path());
    let kept = relaunched.get(&folder("purlis", "fix"));
    assert_eq!(
        Size::of(kept, true),
        Size::Known {
            total: 4096.0,
            build_outputs: 2048.0,
            measured_at: at(0),
            stale: true,
        }
    );
}

#[test]
fn every_byte_field_of_the_bindings_is_a_number_and_no_result_is_serialized() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let bindings = std::fs::read_to_string(root.join("../../app/src/bindings.ts")).unwrap();
    let size = bindings
        .lines()
        .find(|line| line.starts_with("export type Size = "))
        .expect("Size is in the bindings");
    for field in ["total", "build_outputs"] {
        assert!(
            size.contains(&format!("{field}: number")),
            "Size's {field} is a number: {size}"
        );
    }
    let totals = bindings
        .split("export type Totals = {")
        .nth(1)
        .and_then(|rest| rest.split("};").next())
        .expect("Totals is in the bindings");
    for field in [
        "bytes",
        "can_go",
        "can_go_finished",
        "can_go_build_outputs",
        "dormant",
        "dormant_can_go",
        "set_aside_bytes",
    ] {
        assert!(
            totals.contains(&format!("\t{field}: number")),
            "Totals' {field} is a number"
        );
    }
    let source = std::fs::read_to_string(root.join("src/reposmodel.rs")).unwrap();
    assert!(
        !source
            .lines()
            .any(|line| !line.trim_start().starts_with("//") && line.contains("Result<()")),
        "no Result<(), _> is in a serialized struct of the model"
    );
}

#[test]
fn one_row_not_read_yet_leaves_can_go_unknown() {
    // The open sweep has not read every folder: what can go is not known yet, never 0 B.
    let mut rows = a_fixture_of_sizes();
    assert_eq!(rows[6].state, FolderState::NotRead);
    let (_, totals) = tally(&rows, &mid_turn_in_the_fifth);
    assert_eq!(totals.can_go, None);
    assert_eq!(totals.can_go_finished, None);
    assert_eq!(totals.can_go_build_outputs, None);
    assert_eq!(totals.bytes, None, "the row not read yet has no size known");
    assert_eq!(totals.folders, 6, "it is still in no count");
    // Its size kept from a relaunch is known: the bytes are, what can go is still not.
    rows[6].size = known(1.0 * GB, 0.0);
    let (_, totals) = tally(&rows, &mid_turn_in_the_fifth);
    assert_eq!(totals.bytes, Some(311.0 * GB));
    assert_eq!(totals.can_go, None);
    // Every row read: as before.
    rows.pop();
    let (_, totals) = tally(&rows, &mid_turn_in_the_fifth);
    assert_eq!(totals.can_go, Some(66.0 * GB));
}

#[test]
fn a_removing_rows_bytes_leave_the_totals_and_a_set_aside_rows_stand_apart() {
    // R-033: a removing row is drawn but its bytes are out of the totals, and its size is not
    // waited on; a set-aside entry's bytes are `set_aside_bytes`, never the folders' `bytes`
    // nor build outputs that can go.
    let mut rows = a_read_fixture_of_sizes();
    let mut removing = a_row("purlis", 7, FolderState::Removing { by_you: true });
    removing.size = known(500.0 * GB, 100.0 * GB);
    let mut removing_unmeasured = a_row("purlis", 8, FolderState::Removing { by_you: false });
    removing_unmeasured.size = Size::NotMeasured;
    let mut set_aside = a_row(
        "purlis",
        9,
        FolderState::Finished(Removal::SetAside {
            why: SetAsideWhy::CouldNotFinish(FailWhy::DiskFull),
            path: "/trash/01J".to_owned(),
        }),
    );
    set_aside.size = known(7.0 * GB, 3.0 * GB);
    rows.extend([removing, removing_unmeasured, set_aside]);

    let (_, totals) = tally(&rows, &mid_turn_in_the_fifth);

    assert_eq!(totals.bytes, Some(310.0 * GB), "as without them");
    assert_eq!(totals.set_aside_bytes, 7.0 * GB);
    assert_eq!(
        totals.unmeasured, 0,
        "a removing row's size is not waited on"
    );
    assert_eq!(totals.can_go_finished, Some(10.0 * GB));
    assert_eq!(
        totals.can_go_build_outputs,
        Some(56.0 * GB),
        "as without them"
    );
    assert_eq!(totals.folders, 9, "each is still drawn");
}

#[test]
fn a_kept_size_with_no_time_it_can_say_is_not_measured_never_the_epoch() {
    // D28.11: no made-up time. A figure whose time does not read is not drawn as 1970's.
    let kept = crate::measure::sizes::FolderSizes {
        total: Some(2048),
        build_outputs: Some(0),
        measured_at: u64::MAX,
        dirty: false,
    };
    assert_eq!(Size::of(Some(&kept), false), Size::NotMeasured);
    assert_eq!(Size::of(Some(&kept), true), Size::NotMeasured);
}
