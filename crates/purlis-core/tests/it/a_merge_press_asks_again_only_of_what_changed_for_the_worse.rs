// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a newer read does to the question a held merge was asked of** (#10785): nothing where
//! it reads the same, or tighter or greener; another question, in one line that says what
//! changed, where it does not; and where a fact could not be read, neither: the press performs
//! nothing and the person's yes stands.

use std::sync::Mutex;

use purlis_core::forge::checks::{Checks, Ci, EachCheck, Required, RequiredCheck};
use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::mergehold::{
    At, Facts, Holds, LATE, LandAs, MergeForge, MergeKey, Merged, NotMerged, Reread, Ruleset, Seen,
    Unread,
};

fn key() -> MergeKey {
    MergeKey {
        repo: "o/r".try_into().unwrap(),
        number: 12,
        head: "0123456789abcdef0123456789abcdef01234567"
            .try_into()
            .unwrap(),
        base: "main".try_into().unwrap(),
    }
}

/// The checks `each`, by name.
fn checks(each: &[(&str, Ci)]) -> Checks {
    Checks {
        total: Some(each.len() as u64),
        ci: each.iter().map(|(_, ci)| *ci).max().unwrap_or(Ci::NotRun),
        why: None,
        failed: Vec::new(),
        each: each
            .iter()
            .map(|(name, ci)| EachCheck {
                name: (*name).to_owned(),
                app: None,
                ci: *ci,
            })
            .collect(),
    }
}

fn unread_checks() -> Checks {
    Checks {
        total: None,
        ci: Ci::Unknown,
        why: Some(LATE.to_owned()),
        failed: Vec::new(),
        each: Vec::new(),
    }
}

fn requires(names: &[&str]) -> Required {
    Required::Named(
        names
            .iter()
            .map(|name| RequiredCheck {
                name: (*name).to_owned(),
                app: None,
            })
            .collect(),
    )
}

/// `gate` is required and passed, `lint` is not and runs, and a ruleset protects the base.
fn shown() -> Facts {
    Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: checks(&[("gate", Ci::Passed), ("lint", Ci::Running)]),
        required: requires(&["gate"]),
        ruleset: Ruleset::Protects,
        gaps: "the gaps".to_owned(),
        approved_by: Some("ana".to_owned()),
        reviews_read: true,
        squash: false,
        read_at: 1_000,
    }
}

#[derive(Default)]
struct Forge {
    merged: Mutex<u32>,
}

impl MergeForge for Forge {
    fn at(&self, _key: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _key: &MergeKey, _squash: bool) -> Result<Merged, String> {
        *self.merged.lock().unwrap() += 1;
        Ok(Merged::Now)
    }
}

/// An ask of `facts` the person was asked once more of.
fn asked_of(facts: &Facts) -> Holds {
    let holds = Holds::default();
    holds.raise(4, key(), facts.clone(), 1_000);
    holds
        .refresh(4, &key(), key(), facts.clone(), Reread::AsksOnceMore)
        .expect("asked once more");
    assert!(holds.every()[0].asked);
    holds
}

fn press(holds: &Holds, seen: Seen) -> (Result<(), NotMerged>, u32) {
    let forge = Forge::default();
    let window = Answerer::admitted(Admitted::LocalUi).unwrap();
    let pressed = holds.press(4, &key(), seen, window, &forge).map(|_| ());
    let merged = *forge.merged.lock().unwrap();
    (pressed, merged)
}

/// Reads made by the press and by the watch alike.
const READS: [Reread; 2] = [Reread::Presses, Reread::Watches];

#[test]
fn a_read_that_is_the_same_tighter_or_greener_keeps_the_question_and_the_row_drawn_before() {
    purlis_core::unsteered!();
    let unknown = Facts {
        ruleset: Ruleset::Unknown(LATE.to_owned()),
        gaps: String::new(),
        ..shown()
    };
    let unapproved = Facts {
        approved_by: None,
        ..shown()
    };
    let cases: Vec<(&str, Facts, Facts)> = vec![
        ("the same, read later", shown(), shown()),
        (
            "one check more, running",
            shown(),
            Facts {
                checks: checks(&[
                    ("gate", Ci::Passed),
                    ("lint", Ci::Running),
                    ("docs", Ci::Running),
                ]),
                ..shown()
            },
        ),
        (
            "a check that is not required passed",
            shown(),
            Facts {
                checks: checks(&[("gate", Ci::Passed), ("lint", Ci::Passed)]),
                ..shown()
            },
        ),
        (
            "one check more is required, and passed",
            shown(),
            Facts {
                checks: checks(&[("gate", Ci::Passed), ("lint", Ci::Passed)]),
                required: requires(&["gate", "lint"]),
                ..shown()
            },
        ),
        ("a ruleset read that was unknown", unknown, shown()),
        ("an approval gained", unapproved, shown()),
        (
            "reviews the forge did not give",
            shown(),
            Facts {
                approved_by: None,
                reviews_read: false,
                ..shown()
            },
        ),
    ];
    for (what, was, now) in cases {
        for why in READS {
            let holds = asked_of(&was);
            let before = holds.every().remove(0);
            let now = Facts {
                read_at: 1_060,
                ..now.clone()
            };

            holds
                .refresh(4, &key(), key(), now, why)
                .expect("read again");

            let after = holds.every().remove(0);
            assert!(after.asked, "{what}, {why:?}");
            assert_eq!(after.asking.question, before.asking.question, "{what}");
            assert!(
                holds.shows(4, &key(), &before.facts.digest(LandAs::Merge)),
                "{what}: the row drawn before is as good"
            );
            assert_eq!(
                press(&holds, after.facts.ruleset.seen()),
                (Ok(()), 1),
                "{what}, {why:?}"
            );
        }
    }
}

#[test]
fn a_decision_fact_that_changed_is_asked_of_again_in_one_line_that_says_which() {
    purlis_core::unsteered!();
    let with = |change: &dyn Fn(&mut Facts)| {
        let mut facts = shown();
        change(&mut facts);
        facts
    };
    let cases = [
        (
            "its title changed",
            with(&|f| f.title = "Add a parser".to_owned()),
        ),
        ("its author changed", with(&|f| f.author = "eve".to_owned())),
        (
            "the repo now merges by squashing, not by a merge commit",
            with(&|f| f.squash = true),
        ),
        (
            "a ruleset no longer protects its base",
            with(&|f| f.ruleset = Ruleset::None),
        ),
        (
            "purlis can no longer read whether a ruleset protects its base",
            with(&|f| f.ruleset = Ruleset::Unknown("the sign-in may not read it".to_owned())),
        ),
        (
            "the repo's lock changed",
            with(&|f| f.gaps = "one more bypass".to_owned()),
        ),
        (
            "its base no longer requires gate",
            with(&|f| {
                f.checks = checks(&[
                    ("gate", Ci::Passed),
                    ("lint", Ci::Running),
                    ("docs", Ci::Passed),
                ]);
                f.required = requires(&["docs"]);
            }),
        ),
        (
            "lint failed",
            with(&|f| f.checks = checks(&[("gate", Ci::Passed), ("lint", Ci::Failed)])),
        ),
        (
            "gate failed",
            with(&|f| f.checks = checks(&[("gate", Ci::Failed), ("lint", Ci::Running)])),
        ),
        (
            "the approval by ana no longer stands",
            with(&|f| f.approved_by = None),
        ),
        (
            "the approval by ana no longer stands",
            with(&|f| f.approved_by = Some("bo".to_owned())),
        ),
    ];
    for (said, now) in cases {
        for why in READS {
            let holds = asked_of(&shown());
            let before = holds.every().remove(0);
            let now = Facts {
                read_at: 1_060,
                ..now.clone()
            };

            holds
                .refresh(4, &key(), key(), now, why)
                .expect("read again");

            let after = holds.every().remove(0);
            assert!(!after.asked, "{said}, {why:?}");
            assert_ne!(after.asking.question, before.asking.question, "{said}");
            assert_eq!(after.asking.changed.as_deref(), Some(said));
            assert!(
                !holds.shows(4, &key(), &before.facts.digest(LandAs::Merge)),
                "{said}: the row drawn before is stale"
            );
            assert_eq!(
                press(&holds, after.facts.ruleset.seen()),
                (Err(NotMerged::NotAsked), 0),
                "{said}"
            );
        }
    }
}

#[test]
fn a_fact_the_press_could_not_read_performs_nothing_and_keeps_the_yes() {
    purlis_core::unsteered!();
    let late = [
        (
            Unread::Lock,
            Facts {
                ruleset: Ruleset::Unknown(LATE.to_owned()),
                gaps: String::new(),
                ..shown()
            },
        ),
        (
            Unread::Checks,
            Facts {
                checks: unread_checks(),
                ..shown()
            },
        ),
        (
            Unread::Required,
            Facts {
                required: Required::Unread { passing: true },
                ..shown()
            },
        ),
    ];
    for (what, read) in late {
        let holds = asked_of(&shown());
        let read = Facts {
            read_at: 1_060,
            ..read
        };
        holds
            .refresh(4, &key(), key(), read, Reread::Presses)
            .expect("the press's own read");

        assert_eq!(
            press(&holds, Seen::Protects),
            (
                Err(NotMerged::Unread {
                    what,
                    act: LandAs::Merge
                }),
                0
            )
        );
        assert!(holds.every()[0].asked, "{what:?}: the yes stands");

        holds
            .refresh(
                4,
                &key(),
                key(),
                Facts {
                    read_at: 1_120,
                    ..shown()
                },
                Reread::Presses,
            )
            .expect("the same press again");
        assert_eq!(press(&holds, Seen::Protects), (Ok(()), 1), "{what:?}");
    }
}

/// A late read never makes an older read's facts newer: what the ask shows of the checks keeps
/// the time they were read, and an older read still replaces nothing.
#[test]
fn a_late_read_keeps_the_time_its_checks_were_read_and_an_older_read_replaces_nothing() {
    purlis_core::unsteered!();
    let holds = asked_of(&shown());
    let late = Facts {
        checks: unread_checks(),
        read_at: 1_060,
        ..shown()
    };
    holds
        .refresh(4, &key(), key(), late, Reread::Watches)
        .unwrap();
    assert_eq!(holds.every()[0].facts.read_at, 1_000, "as of the last read");

    let older = Facts {
        ruleset: Ruleset::None,
        read_at: 1_030,
        ..shown()
    };
    holds
        .refresh(4, &key(), key(), older, Reread::Watches)
        .unwrap();

    assert_eq!(holds.every()[0].facts.ruleset, Ruleset::Protects);
    assert!(holds.every()[0].asked);
}

#[test]
fn no_press_acts_while_a_required_check_runs_or_has_not_reported() {
    purlis_core::unsteered!();
    for each in [&[("gate", Ci::Running), ("lint", Ci::Failed)][..], &[]] {
        let waiting = Facts {
            checks: checks(each),
            ..shown()
        };
        let holds = Holds::default();
        holds.raise(4, key(), waiting.clone(), 1_000);
        holds
            .refresh(4, &key(), key(), waiting, Reread::AsksOnceMore)
            .unwrap();

        assert!(!holds.every()[0].asked);
        assert_eq!(holds.every()[0].facts.judged().ci, Ci::Running);
        assert_eq!(
            press(&holds, Seen::Protects),
            (
                Err(NotMerged::WaitsForChecks {
                    checks: "gate".to_owned(),
                    act: LandAs::Merge
                }),
                0
            )
        );
    }
}
