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
    At, Facts, Holds, LATE, LandAs, MergeForge, MergeKey, Merged, NamedChecks, NotMerged, Reread,
    Ruleset, Seen, Unread,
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
        skips_checks: None,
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
            // A required check that failed offers no press at all (#10798).
            let refused = if said == "gate failed" {
                NotMerged::ChecksFailed {
                    checks: NamedChecks::of(&["gate".to_owned()]),
                    act: LandAs::Merge,
                }
            } else {
                NotMerged::NotAsked
            };
            assert_eq!(
                press(&holds, after.facts.ruleset.seen()),
                (Err(refused), 0),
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
                    act: LandAs::Merge,
                    why: (what == Unread::Lock).then(|| LATE.to_owned()),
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

/// Two surfaces press one ask at once: the second's read of the lock came late, and the first's
/// question, whose own read of it came late too, is no read of it. Only a read that gave the lock
/// lets a press act.
#[test]
fn a_fact_a_press_could_not_read_stays_unread_until_a_read_gives_it() {
    purlis_core::unsteered!();
    let late = |read_at| Facts {
        ruleset: Ruleset::Unknown(LATE.to_owned()),
        gaps: String::new(),
        read_at,
        ..shown()
    };
    let unread = (
        Err(NotMerged::Unread {
            what: Unread::Lock,
            act: LandAs::Merge,
            why: Some(LATE.to_owned()),
        }),
        0,
    );
    let holds = asked_of(&shown());
    let read = |facts: Facts, why: Reread| {
        holds.refresh(4, &key(), key(), facts, why).expect("read");
    };
    read(late(1_060), Reread::Presses);

    for why in [Reread::AsksOnceMore, Reread::Watches, Reread::Presses] {
        read(late(1_061), why);
        assert_eq!(press(&holds, Seen::Protects), unread, "{why:?}");
    }
    // Neither does one made before the read that missed it.
    read(shown(), Reread::AsksOnceMore);
    assert_eq!(press(&holds, Seen::Protects).1, 0, "an older read");

    let given = Facts {
        read_at: 1_120,
        ..shown()
    };
    read(given, Reread::AsksOnceMore);
    assert_eq!(press(&holds, Seen::Protects), (Ok(()), 1));
}

/// #11165: the row said purlis could not tell whether the base is protected, and the press's own read
/// of the lock failed too, though the required checks read and passed. The press performs nothing,
/// in the forge's own words for it, and the yes stands; a read that answers lets one press act. A
/// lock the forge refuses for good is no such read: the row said so, and the press acts.
#[test]
fn a_press_whose_lock_read_failed_performs_nothing_though_the_row_never_showed_the_lock() {
    purlis_core::unsteered!();
    let with = |ruleset: &Ruleset, read_at| Facts {
        ruleset: ruleset.clone(),
        gaps: String::new(),
        read_at,
        ..shown()
    };
    let late = Ruleset::Unknown(LATE.to_owned());
    let failed = Ruleset::NotYet("HTTP 502".to_owned());
    let refused = Ruleset::Unknown("the sign-in may not read it".to_owned());
    for (was, now, says) in [
        (&failed, &failed, "HTTP 502"),
        (&late, &failed, "HTTP 502"),
        (&failed, &late, "HTTP 502"),
        (&late, &late, LATE),
        (&refused, &failed, "HTTP 502"),
    ] {
        let holds = asked_of(&with(was, 1_000));
        let question = holds.every()[0].asking.question;
        holds
            .refresh(4, &key(), key(), with(now, 1_060), Reread::Presses)
            .expect("the press's own read");

        let (pressed, merged) = press(&holds, Seen::Unknown);
        assert_eq!(merged, 0, "{was:?}, then {now:?}: nothing is merged");
        let why = pressed.expect_err("nothing was done");
        assert!(
            matches!(
                why,
                NotMerged::Unread {
                    what: Unread::Lock,
                    ..
                }
            ),
            "{why:?}"
        );
        let said = why.to_string();
        assert!(said.contains(says), "{was:?}, then {now:?}: {said}");
        assert!(said.contains("Your answer still stands"), "{said}");
        let ask = holds.every().remove(0);
        assert!(ask.asked, "the yes stands");
        assert_eq!(ask.asking.question, question, "the same question");

        let given = Facts {
            read_at: 1_120,
            ..shown()
        };
        holds
            .refresh(4, &key(), key(), given, Reread::Presses)
            .expect("the same press again");
        assert_eq!(press(&holds, Seen::Protects), (Ok(()), 1));
    }

    let holds = asked_of(&with(&refused, 1_000));
    holds
        .refresh(4, &key(), key(), with(&refused, 1_060), Reread::Presses)
        .expect("the press's own read");
    assert_eq!(press(&holds, Seen::Unknown), (Ok(()), 1), "as the row said");
}

/// Which checks the base requires is not known: no press is offered or performed, in words that
/// say purlis asks again itself, and the watch's read that gives them brings the press back with
/// the person's yes as it stood.
#[test]
fn no_press_acts_while_which_checks_the_base_requires_is_not_read() {
    purlis_core::unsteered!();
    let unread = |read_at| Facts {
        required: Required::Unread,
        read_at,
        ..shown()
    };
    let refused = |stands| {
        let act = LandAs::Merge;
        (Err(NotMerged::RequiredUnread { act, stands }), 0)
    };
    let holds = asked_of(&shown());
    holds
        .refresh(4, &key(), key(), unread(1_060), Reread::Presses)
        .unwrap();
    assert!(holds.every()[0].required_unread());
    assert_eq!(press(&holds, Seen::Protects), refused(true));

    let given = Facts {
        read_at: 1_090,
        ..shown()
    };
    let watched = holds.watch(&|_, _| None, &|_, _| Some((key(), given.clone())));
    assert_eq!(watched.len(), 1, "the row is drawn again");
    assert!(!holds.every()[0].required_unread());
    assert_eq!(press(&holds, Seen::Protects), (Ok(()), 1), "the yes stands");

    // Never read at all, nobody is asked of it.
    let holds = Holds::default();
    holds.raise(4, key(), unread(1_000), 1_000);
    holds
        .refresh(4, &key(), key(), unread(1_060), Reread::AsksOnceMore)
        .unwrap();
    assert!(!holds.every()[0].asked);
    assert_eq!(press(&holds, Seen::Protects), refused(false));
    // #11125: a yes that stands is said, and only then.
    for stands in [true, false] {
        let act = LandAs::Enqueue;
        let said = NotMerged::RequiredUnread { act, stands }.to_string();
        assert!(said.contains("asks the forge again by itself"), "{said}");
        assert_eq!(said.contains("Your answer still stands"), stands, "{said}");
    }
}

/// Which checks the base requires can't be read as things stand: no press is offered or performed,
/// in words that say why and what to do and never that purlis asks again; a late read is no news
/// of it. The chat that asks again is what has it read again.
#[test]
fn required_checks_that_cannot_be_read_as_things_stand_offer_no_press_and_say_what_to_do() {
    purlis_core::unsteered!();
    let with = |required, read_at| Facts {
        required,
        read_at,
        ..shown()
    };
    let refuses = || Required::Refused("GitHub answered 403.".to_owned());
    let why = refuses().stands().unwrap();
    let refused = (Err(NotMerged::RequiredRefused { why: why.clone() }), 0);
    let holds = asked_of(&shown());
    holds
        .refresh(4, &key(), key(), with(refuses(), 1_060), Reread::Presses)
        .unwrap();
    let one = holds.every().remove(0);
    assert!(!one.required_unread(), "the watch does not ask for them");
    assert_eq!(press(&holds, Seen::Protects), refused);
    let said = NotMerged::RequiredRefused { why }.to_string();
    assert_eq!(
        said,
        "purlis can't read which checks its base requires, so nothing was done: GitHub answered 403. \
         Merge it on the forge, or put that right and have the chat ask again"
    );
    assert!(!said.contains("by itself"), "{said}");

    let late = with(Required::Unread, 1_090);
    holds
        .refresh(4, &key(), key(), late, Reread::Watches)
        .unwrap();
    assert!(!holds.every()[0].required_unread(), "no news");
    assert_eq!(press(&holds, Seen::Protects), refused);

    holds.raise(4, key(), with(Required::Unread, 1_120), 1_120);
    assert!(
        holds.every()[0].required_unread(),
        "asked again: read again"
    );
    holds.raise(4, key(), with(requires(&["gate"]), 1_150), 1_150);
    assert_eq!(holds.every()[0].held_back(), None);
    let (answer, merged) = press(&holds, Seen::Protects);
    assert_eq!(
        (answer, merged),
        (Err(NotMerged::NotAsked), 0),
        "asked anew"
    );
}

/// What a press hands back is of which checks the base requires too: facts that differ only in
/// them are not the same to the person, though every other word of the row is.
#[test]
fn facts_that_differ_only_in_which_checks_the_base_requires_have_other_digests() {
    purlis_core::unsteered!();
    let app = |app| {
        Required::Named(vec![RequiredCheck {
            name: "gate".to_owned(),
            app,
        }])
    };
    let digests: Vec<String> = [
        requires(&["gate"]),
        requires(&["gate", "docs"]),
        requires(&["gate\u{1f}docs"]),
        app(Some(7)),
        app(Some(8)),
        Required::Named(Vec::new()),
        Required::Unnamed,
        Required::Unread,
        Required::Refused("no".to_owned()),
    ]
    .into_iter()
    .map(|required| {
        let facts = Facts {
            checks: checks(&[("gate", Ci::Passed), ("docs", Ci::Passed)]),
            required,
            ..shown()
        };
        facts.digest(LandAs::Merge)
    })
    .collect();
    let mut told_apart = digests.clone();
    told_apart.sort();
    told_apart.dedup();
    assert_eq!(told_apart.len(), digests.len(), "{digests:?}");
}

/// A required check passed by its own app when the person was asked, and by a status that names no
/// app now, is asked of again; one that was waited for is not, since no yes was given over it.
#[test]
fn a_check_whose_app_is_no_longer_known_is_asked_of_again() {
    purlis_core::unsteered!();
    let by = |app, ci| {
        let mut checks = checks(&[("gate", ci)]);
        checks.each[0].app = app;
        Facts {
            checks,
            required: Required::Named(vec![RequiredCheck {
                name: "gate".to_owned(),
                app: Some(7),
            }]),
            ..shown()
        }
    };
    let watched = |holds: Holds, now: Facts| {
        let now = Facts {
            read_at: 1_060,
            ..now
        };
        holds
            .refresh(4, &key(), key(), now, Reread::Watches)
            .unwrap();
        holds.every().remove(0).asking.changed
    };
    assert_eq!(
        watched(asked_of(&by(Some(7), Ci::Passed)), by(None, Ci::Passed)).as_deref(),
        Some("purlis can no longer tell which app passed gate")
    );
    let greener = [
        (by(None, Ci::Passed), by(Some(7), Ci::Passed)),
        (by(None, Ci::Passed), by(None, Ci::Passed)),
    ];
    for (was, now) in greener {
        assert_eq!(watched(asked_of(&was), now), None);
    }
    let waited = Holds::default();
    waited.raise(4, key(), by(None, Ci::Running), 1_000);
    assert_eq!(watched(waited, by(None, Ci::Passed)), None);
    let running = asked_of(&Facts {
        required: requires(&[]),
        ..by(None, Ci::Running)
    });
    assert_eq!(
        watched(running, by(None, Ci::Passed)).as_deref(),
        Some("purlis can't tell which app passed gate"),
        "it had not passed when they were asked"
    );
    // Offered, and performed: the forge holds it to the app.
    let holds = asked_of(&by(None, Ci::Passed));
    assert_eq!(press(&holds, Seen::Protects), (Ok(()), 1));
}

/// What the ask says changed is of its last question: gone once the person is asked of it as it
/// is, and new where the question is put anew by whatever else.
#[test]
fn what_changed_is_said_of_the_last_question_and_never_of_one_before() {
    purlis_core::unsteered!();
    let changed = |holds: &Holds| holds.every().remove(0).asking.changed;
    let titled = Facts {
        title: "Add a parser".to_owned(),
        read_at: 1_060,
        ..shown()
    };
    let holds = asked_of(&shown());
    holds
        .refresh(4, &key(), key(), titled.clone(), Reread::Watches)
        .unwrap();
    assert_eq!(changed(&holds).as_deref(), Some("its title changed"));

    holds
        .refresh(4, &key(), key(), titled.clone(), Reread::AsksOnceMore)
        .unwrap();
    assert_eq!(changed(&holds), None, "asked of it as it is");

    holds.raise_as(4, key(), titled, LandAs::Enqueue, 1_061);
    assert!(!holds.every()[0].asked);
    assert!(
        changed(&holds).is_some_and(|said| said.starts_with("its chat now asks to ")),
        "another act is another question"
    );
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
                    checks: NamedChecks::of(&["gate".to_owned()]),
                    act: LandAs::Merge
                }),
                0
            )
        );
    }
}

/// #10798: a required check that failed, or whose state purlis does not know, takes the press away
/// and is named in the refusal. The press comes back once the check passes at the same head.
#[test]
fn no_press_acts_while_a_required_check_failed_or_its_state_is_not_known() {
    purlis_core::unsteered!();
    let cases = [
        (
            "failed",
            checks(&[("gate", Ci::Failed), ("lint", Ci::Passed)]),
        ),
        ("a state not known", checks(&[("gate", Ci::Unknown)])),
        ("checks not read", unread_checks()),
    ];
    for (what, checks) in cases {
        let stopped = Facts { checks, ..shown() };
        let holds = Holds::default();
        holds.raise(4, key(), stopped.clone(), 1_000);
        holds
            .refresh(4, &key(), key(), stopped, Reread::AsksOnceMore)
            .unwrap();

        assert!(!holds.every()[0].asked, "{what}: nobody is asked");
        let (pressed, merged) = press(&holds, Seen::Protects);
        assert_eq!(merged, 0, "{what}");
        let said = pressed.expect_err(what).to_string();
        assert!(said.contains("gate"), "{what}: {said}");

        let passed = Facts {
            read_at: 1_060,
            ..shown()
        };
        holds
            .refresh(4, &key(), key(), passed.clone(), Reread::Watches)
            .unwrap();
        assert_eq!(holds.every()[0].held_back(), None, "{what}: offered again");
        holds
            .refresh(4, &key(), key(), passed, Reread::AsksOnceMore)
            .unwrap();
        assert_eq!(press(&holds, Seen::Protects), (Ok(()), 1), "{what}");
    }
}

/// #11058: a refusal over required checks speaks of one check as one, and says a way out that works
/// where asking the forge again never would: it gave a state purlis does not know.
#[test]
fn a_refusal_over_required_checks_agrees_with_how_many_and_names_a_way_out() {
    purlis_core::unsteered!();
    let refusal = |names: &[&str], ci: Ci| {
        let each: Vec<(&str, Ci)> = names.iter().map(|name| (*name, ci)).collect();
        let facts = Facts {
            checks: checks(&each),
            required: requires(names),
            ..shown()
        };
        let holds = Holds::default();
        holds.raise(4, key(), facts, 1_000);
        holds.every()[0].held_back().expect("no press").to_string()
    };
    let (one, two) = (&["gate"][..], &["gate", "web"][..]);
    let cases = [
        (
            one,
            Ci::Failed,
            "a required check failed (gate), so nothing was done. Re-run it on the forge, or have \
             the chat push a fix. Merge is offered once it passes",
        ),
        (
            two,
            Ci::Failed,
            "required checks failed (gate, web), so nothing was done. Re-run them on the forge, or \
             have the chat push a fix. Merge is offered once they pass",
        ),
        (
            one,
            Ci::Running,
            "waiting for a required check (gate), so nothing was done. Merge is offered once it \
             passes",
        ),
        (
            two,
            Ci::Running,
            "waiting for required checks (gate, web), so nothing was done. Merge is offered once \
             they pass",
        ),
        (
            one,
            Ci::Unknown,
            "purlis can't tell whether this required check passed (gate), so nothing was done. It \
             asks the forge again by itself, and offers Merge once it passes. You can also merge \
             the request on the forge",
        ),
        (
            two,
            Ci::Unknown,
            "purlis can't tell whether these required checks passed (gate, web), so nothing was \
             done. It asks the forge again by itself, and offers Merge once they pass. You can also \
             merge the request on the forge",
        ),
    ];
    for (names, ci, said) in cases {
        assert_eq!(refusal(names, ci), said);
    }
}

/// #10785: a chat can post a commit status itself. Where the sign-in can bypass the rule that names
/// the check's app, the forge would not check whose the status is, so no press is offered or
/// performed until the app's own check passes, and a lock read late takes nothing of that back.
#[test]
fn a_status_alone_offers_no_press_where_the_sign_in_can_bypass_the_rule_that_names_its_app() {
    purlis_core::unsteered!();
    let by = |app, skips_checks, read_at| {
        let mut checks = checks(&[("gate", Ci::Passed)]);
        checks.each[0].app = app;
        Facts {
            checks,
            required: Required::Named(vec![RequiredCheck {
                name: "gate".to_owned(),
                app: Some(7),
            }]),
            skips_checks,
            read_at,
            ..shown()
        }
    };
    let alone = || {
        Err(NotMerged::StatusAlone {
            checks: "gate".to_owned(),
            act: LandAs::Merge,
        })
    };
    // Not known, or known not to: the forge holds the merge to the app.
    for skips in [None, Some(false)] {
        let holds = asked_of(&by(None, skips, 1_000));
        assert_eq!(press(&holds, Seen::Protects), (Ok(()), 1), "{skips:?}");
    }

    let holds = asked_of(&by(None, Some(false), 1_000));
    let watch = |facts| {
        holds
            .refresh(4, &key(), key(), facts, Reread::Watches)
            .unwrap();
    };
    watch(by(None, Some(true), 1_060));
    assert_eq!(press(&holds, Seen::Protects), (alone(), 0));
    watch(by(None, None, 1_090));
    assert_eq!(press(&holds, Seen::Protects), (alone(), 0), "no news of it");
    let said = alone().unwrap_err().to_string();
    assert!(said.contains("only a commit status passed gate"), "{said}");
    assert!(said.contains("can bypass that rule"), "{said}");

    watch(by(Some(7), None, 1_120));
    assert_eq!(holds.every()[0].held_back(), None, "the app's own passed");
    let digest = |skips| by(None, skips, 1_000).digest(LandAs::Merge);
    assert_ne!(digest(Some(true)), digest(Some(false)));
}
