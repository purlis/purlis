// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! F2.1 (#8152): every kept reason in window words, with its next step (R-297, R-630, R-435),
//! word for word from spec.md's Window copy rows whose owner is F2.1 (design §7.1's table).

use jiff::tz::TimeZone;

use super::*;
use crate::dispatchplace::HostUnknown;
use crate::finished::{NotFinished, Unasked};
use crate::reposmodel::{Facts, Marked, Reading, SetAsideNote, Young};
use crate::settings::Source;
use crate::sweep::{Because, Kept, Limits, Removal, SetAsideWhy, said as sweep_said};

fn now() -> Now {
    Now {
        at: "2026-12-03T15:30:00Z".parse().expect("a time"),
        zone: TimeZone::UTC,
    }
}

fn kept(kept: Vec<Kept>) -> Facts {
    Facts {
        reading: Some(Reading {
            finished: None,
            kept,
        }),
        ..Facts::default()
    }
}

fn finished(removal: Removal) -> Facts {
    Facts {
        reading: Some(Reading {
            finished: Some(removal),
            kept: Vec::new(),
        }),
        ..Facts::default()
    }
}

fn not(not: NotFinished) -> Facts {
    kept(vec![Kept::Not(not)])
}

/// Each reason of `facts`, as the window says it: its words, then its next step.
fn sentences(facts: &Facts) -> Vec<String> {
    said(facts, &Limits::default(), &now())
        .iter()
        .map(Reason::sentence)
        .collect()
}

/// One row of the table: the facts, and the one sentence the window says of them.
struct Row {
    what: &'static str,
    facts: Facts,
    says: &'static str,
}

fn table() -> Vec<Row> {
    let paths = |p: &[&str]| p.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
    let set_aside = |why: SetAsideWhy| Facts {
        reading: Some(Reading::default()),
        mark: Some(Marked {
            by_you: false,
            set_aside: Some(SetAsideNote {
                why,
                path: "/trash/01J".to_owned(),
            }),
            path_gone: false,
        }),
        ..Facts::default()
    };
    let unknown = |host| {
        kept(vec![Kept::HeldNotKnown {
            why: "purlis does not know yet which chats are open".to_owned(),
            host,
        }])
    };
    vec![
        Row {
            what: "Uncommitted",
            facts: not(NotFinished::Uncommitted(paths(&["a.md"]))),
            says: "Has uncommitted changes (`a.md`). Commit or discard them.",
        },
        Row {
            what: "AheadUnasked, not checked yet",
            facts: not(NotFinished::AheadUnasked(Unasked::NotAskedYet(
                "no forge was asked".to_owned(),
            ))),
            says: "purlis has not checked its pull request yet.",
        },
        Row {
            what: "AheadUnasked, offline",
            facts: not(NotFinished::AheadUnasked(Unasked::Offline(
                "error connecting to api.github.com".to_owned(),
            ))),
            says: "Has commits that are not merged, and purlis could not ask about a pull \
                   request: the forge could not be reached.",
        },
        Row {
            what: "AheadUnasked, no forge",
            facts: not(NotFinished::AheadUnasked(Unasked::NoForge(
                "origin is on no forge purlis knows".to_owned(),
            ))),
            says: "Has commits that are not merged, and purlis could not ask about a pull \
                   request: no forge is set up for this clone.",
        },
        Row {
            what: "AheadUnasked, other",
            facts: not(NotFinished::AheadUnasked(Unasked::Other(
                "the forge named\n'abc' as the head".to_owned(),
            ))),
            says: "Has commits that are not merged, and purlis could not ask about a pull \
                   request: the forge named 'abc' as the head.",
        },
        Row {
            what: "Unread, an owner's cause",
            facts: not(NotFinished::Unread(
                "Permission denied (os error 13)".to_owned(),
            )),
            says: "purlis could not read this folder: Permission denied (os error 13). Check \
                   who owns it.",
        },
        Row {
            what: "Unread, any other cause",
            facts: not(NotFinished::Unread(
                "git would not say what api · fix holds".to_owned(),
            )),
            says: "purlis could not read this folder: git would not say what api · fix holds. \
                   Run `git status` in it to see.",
        },
        Row {
            what: "LinkedInto",
            facts: not(NotFinished::LinkedInto(vec!["api · flakes".to_owned()])),
            says: "`flakes` uses files from it.",
        },
        Row {
            what: "Ahead",
            facts: not(NotFinished::Ahead),
            says: "Has commits that are not merged or in a pull request.",
        },
        Row {
            what: "ClosedNotOnOrigin(n)",
            facts: not(NotFinished::ClosedNotOnOrigin(8015)),
            says: "Pull request #8015 closed without merging, and its commits are not pushed. \
                   Push the branch, or delete it.",
        },
        Row {
            what: "Ignored",
            facts: not(NotFinished::Ignored(paths(&[".env"]))),
            says: "Has files git ignores that a build did not make (`.env`).",
        },
        Row {
            what: "OwnState",
            facts: not(NotFinished::OwnState(paths(&["refs/bisect/bad"]))),
            says: "Has git state of its own, such as a bisect in progress.",
        },
        Row {
            what: "task running",
            facts: kept(vec![Kept::Task(
                "its task 'Fix it' has not ended".to_owned(),
            )]),
            says: "Its task is still running.",
        },
        Row {
            what: "open request",
            facts: Facts {
                open_request: Some(8015),
                ..not(NotFinished::Ahead)
            },
            says: "Pull request #8015 is open.",
        },
        Row {
            what: "held (Finished(Held))",
            facts: finished(Removal::Held {
                by: "Fix the queue".to_owned(),
            }),
            says: "“Fix the queue” holds it. Close that chat, or mark the branch done.",
        },
        Row {
            what: "held (Working)",
            facts: kept(vec![Kept::HeldBy {
                by: "Fix the queue".to_owned(),
                why: "an open chat stands in it".to_owned(),
            }]),
            says: "“Fix the queue” holds it. Close that chat, or mark the branch done.",
        },
        Row {
            what: "held, not known: the host has not answered",
            facts: unknown(Some(HostUnknown::NotAnswered)),
            says: "purlis does not know yet which chats are open: the session host has not \
                   answered. purlis asks again on its next look.",
        },
        Row {
            what: "held, not known: an unnamed chat or claims unread, no cause (D28.31)",
            facts: unknown(None),
            says: "purlis does not know yet which chats are open.",
        },
        Row {
            what: "held, not known: the link is lost",
            facts: unknown(Some(HostUnknown::LinkLost)),
            says: "purlis does not know yet which chats are open: it lost its link to the \
                   session host. purlis asks again once the host is back.",
        },
        Row {
            what: "held, not known: the host is older",
            facts: unknown(Some(HostUnknown::HostTooOld)),
            says: "purlis does not know yet which chats are open: the session host is older \
                   than this purlis. Restart the session host to update it.",
        },
        Row {
            what: "locked",
            facts: kept(vec![Kept::Locked(Some("moving it".to_owned()))]),
            says: "Git has this folder locked.",
        },
        Row {
            what: "mount",
            facts: kept(vec![Kept::Mounted(
                "Another disk is mounted inside it, so purlis leaves it.".to_owned(),
            )]),
            says: "Another disk is mounted inside it, so purlis leaves it.",
        },
        Row {
            what: "on another disk",
            facts: finished(Removal::Due).other_disk(),
            says: "It is on another disk, so purlis does not remove it by itself.",
        },
        Row {
            what: "git busy",
            facts: kept(vec![Kept::GitLock(sweep_said::GIT_BUSY.to_owned())]),
            says: "Git is busy in this folder.",
        },
        Row {
            what: "Gone",
            facts: Facts {
                gone: true,
                ..kept(Vec::new())
            },
            says: "Its folder is gone from the disk. Git still lists it.",
        },
        Row {
            what: "NotWorkedIn",
            facts: Facts {
                young: Some(Young {
                    worked_in: false,
                    until: now().at,
                    restored: false,
                }),
                ..finished(Removal::Due)
            },
            says: "Nobody has worked in it, so purlis leaves it. Remove it yourself when you \
                   like.",
        },
        Row {
            what: "Young (cut)",
            facts: Facts {
                young: Some(Young {
                    worked_in: true,
                    // Cut an hour ago, with the default 24-hour grace.
                    until: "2026-12-04T14:30:00Z".parse().expect("a time"),
                    restored: false,
                }),
                ..finished(Removal::Due)
            },
            says: "Made today. purlis removes it after 24 hours, or once its work merges.",
        },
        Row {
            what: "Young (restored)",
            facts: Facts {
                young: Some(Young {
                    worked_in: true,
                    until: now().at,
                    restored: true,
                }),
                restored_at: Some("2026-11-29T10:00:00Z".parse().expect("a time")),
                ..finished(Removal::Due)
            },
            says: "Restored on 29 Nov. purlis leaves it until it is worked in again.",
        },
        Row {
            what: "NotWorkedIn (restored)",
            facts: Facts {
                young: Some(Young {
                    worked_in: false,
                    until: now().at,
                    restored: true,
                }),
                restored_at: Some("2026-11-29T10:00:00Z".parse().expect("a time")),
                ..finished(Removal::Due)
            },
            says: "Restored on 29 Nov. purlis leaves it until it is worked in again.",
        },
        Row {
            what: "restored, its day not known",
            facts: Facts {
                young: Some(Young {
                    worked_in: false,
                    until: now().at,
                    restored: true,
                }),
                ..finished(Removal::Due)
            },
            says: "Restored. purlis leaves it until it is worked in again.",
        },
        Row {
            what: "Proposed, off",
            facts: finished(Removal::Proposed(Because::TurnedOff { by: Source::Shared })),
            says: "Finished. Remove finished folders is off.",
        },
        Row {
            what: "Proposed, no yes",
            facts: finished(Removal::Proposed(Because::NotChosenYet)),
            says: "Finished. purlis is waiting for your answer above.",
        },
        Row {
            what: "Proposed, listed",
            facts: finished(Removal::Proposed(Because::Listed)),
            says: "Finished. Listed: you are asked before it is removed.",
        },
        Row {
            what: "Proposed, other window",
            facts: finished(Removal::Proposed(Because::AnotherWindowSweeps)),
            says: "Another purlis window removes finished folders for this project.",
        },
        Row {
            what: "NewerVersion (R-435)",
            facts: finished(Removal::Proposed(Because::NewerVersion)),
            says: "A newer purlis is managing this project's folders. Update purlis to remove \
                   folders here again.",
        },
        Row {
            what: "SetAside(ChangedAfterRemoval)",
            facts: set_aside(SetAsideWhy::ChangedAfterRemoval),
            says: "purlis kept this folder aside: files changed while it was being removed. It \
                   is at `/trash/01J`.",
        },
        Row {
            what: "SetAside(Unreadable)",
            facts: set_aside(SetAsideWhy::Unreadable),
            says: "purlis kept this folder aside: it could not read its own record of the \
                   removal. It is at `/trash/01J`.",
        },
        Row {
            what: "SetAside(Unexpected)",
            facts: set_aside(SetAsideWhy::Unexpected),
            says: "purlis kept this folder aside: it found it where it did not expect it. It is \
                   at `/trash/01J`.",
        },
    ]
}

impl Facts {
    fn other_disk(self) -> Self {
        Self {
            other_disk: true,
            ..self
        }
    }
}

#[test]
fn each_kept_reason_reads_its_window_words() {
    let mut wrong = Vec::new();
    for row in table() {
        let said = sentences(&row.facts);
        if said != [row.says] {
            wrong.push(format!("{}: {said:?}\n  wanted {:?}", row.what, row.says));
        }
    }
    // The `{why}` slots, each with a fixed `{why}`: at run time a `FailWhy`'s words fill them.
    let slots = [
        (
            failed("something has files open in it").sentence(),
            "purlis could not remove it: something has files open in it.",
        ),
        (
            set_aside_could_not_finish("something has files open in it", "/trash/01J").sentence(),
            "purlis moved this folder aside and could not finish: something has files open in \
             it. It is at `/trash/01J`.",
        ),
    ];
    for (said, wanted) in slots {
        if said != wanted {
            wrong.push(format!("{said:?}\n  wanted {wanted:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_failed_removal_offers_try_again_as_an_act_not_as_words() {
    let reason = failed("something has files open in it");
    assert_eq!(reason.act, Some(Act::TryAgain));
    assert!(!reason.sentence().contains("Try again"), "{reason:?}");
}

#[test]
fn a_gone_folder_offers_forget_it() {
    let facts = Facts {
        gone: true,
        ..kept(Vec::new())
    };
    let reasons = said(&facts, &Limits::default(), &now());
    assert_eq!(reasons[0].act, Some(Act::Forget), "{reasons:?}");
}

#[test]
fn no_reason_s_words_say_worktree() {
    let mut said_it = Vec::new();
    for row in table() {
        for reason in said(&row.facts, &Limits::default(), &now()) {
            if reason.sentence().to_lowercase().contains("worktree") {
                said_it.push(reason.sentence());
            }
        }
    }
    // The core's own clauses carry `purlis worktree done` and git's "worktree"; none reaches
    // the window through a reason.
    // And git's own record of a branch folder, `.git/worktrees/<name>`, is said as what it is.
    for unread in [
        not(NotFinished::Unread(
            "git would not say what purlis · fix is: run `purlis worktree done`".to_owned(),
        )),
        not(NotFinished::Unread(
            "fatal: not a git repository: /p/.git/worktrees/fix".to_owned(),
        )),
    ] {
        for reason in said(&unread, &Limits::default(), &now()) {
            if reason.sentence().to_lowercase().contains("worktree") {
                said_it.push(reason.sentence());
            }
        }
    }
    assert!(said_it.is_empty(), "{said_it:#?}");
}

#[test]
fn each_reason_kind_is_the_kind_reasons_names() {
    // `said` and `reasons` walk the same facts: where a folder is not finished, their kinds
    // agree, so the row's tooltip and its Working sub-group read one cause.
    for row in table() {
        let kinds: Vec<ReasonKind> = said(&row.facts, &Limits::default(), &now())
            .iter()
            .map(|reason| reason.kind.clone())
            .collect();
        let named = crate::reposmodel::reasons(&row.facts);
        if !named.is_empty() {
            assert_eq!(kinds, named, "{}", row.what);
        }
    }
}

#[test]
fn every_reason_of_a_folder_with_three_is_said() {
    let facts = kept(vec![
        Kept::Task("its task 'Fix it' has not ended".to_owned()),
        Kept::Not(NotFinished::Several(vec![
            NotFinished::Uncommitted(vec!["a.md".to_owned()]),
            NotFinished::Ignored(vec![".env".to_owned()]),
        ])),
    ]);
    assert_eq!(
        sentences(&facts),
        [
            "Its task is still running.",
            "Has uncommitted changes (`a.md`). Commit or discard them.",
            "Has files git ignores that a build did not make (`.env`).",
        ]
    );
}

#[test]
fn a_chat_s_title_and_git_s_paths_are_said_as_one_plain_line() {
    let facts = finished(Removal::Held {
        by: "Fix\nthe\u{202e} queue".to_owned(),
    });
    assert_eq!(
        sentences(&facts),
        ["“Fix the queue” holds it. Close that chat, or mark the branch done."]
    );
    let facts = not(NotFinished::Uncommitted(vec!["a\nb.md".to_owned()]));
    assert_eq!(
        sentences(&facts),
        ["Has uncommitted changes (`a b.md`). Commit or discard them."]
    );
}

#[test]
fn the_cut_sentence_states_the_grace_from_limits() {
    // The grace's hours come from `Limits`, never a literal (R-003).
    let limits = Limits {
        grace: std::time::Duration::from_secs(48 * 60 * 60),
        ..Limits::default()
    };
    let facts = Facts {
        young: Some(Young {
            worked_in: true,
            until: "2026-12-05T14:30:00Z".parse().expect("a time"),
            restored: false,
        }),
        ..finished(Removal::Due)
    };
    let said: Vec<String> = said(&facts, &limits, &now())
        .iter()
        .map(Reason::sentence)
        .collect();
    assert_eq!(
        said,
        ["Made today. purlis removes it after 48 hours, or once its work merges."]
    );
}

#[test]
fn a_hold_that_names_no_chat_is_said_without_a_title() {
    // A stand with no claim, or a title that is nothing once made one line, names no chat:
    // quoting "a chat" would read as a chat's title.
    for by in ["a chat", "\u{202e}\n"] {
        assert_eq!(
            held(by).sentence(),
            "An open chat holds it. Close that chat, or mark the branch done.",
            "{by:?}"
        );
    }
    assert_eq!(
        held("Fix the login form").sentence(),
        "“Fix the login form” holds it. Close that chat, or mark the branch done."
    );
}

fn said_with(facts: &Facts, limits: &Limits, now: &Now) -> Vec<String> {
    said(facts, limits, now)
        .iter()
        .map(Reason::sentence)
        .collect()
}

#[test]
fn an_unread_cause_keeps_its_words_and_loses_only_the_command_that_clears_it() {
    // A piece or a path naming "worktree" is the folder's own name, not a command: the cause
    // keeps it, and only the backticked `purlis …` clause goes, with what follows it kept.
    let read = |why: &str| {
        said_with(
            &not(NotFinished::Unread(why.to_owned())),
            &Limits::default(),
            &now(),
        )
    };
    assert_eq!(
        read("git would not say what app · worktree-tools ignores"),
        [
            "purlis could not read this folder: git would not say what app · worktree-tools \
          ignores. Run `git status` in it to see."
        ]
    );
    assert_eq!(
        read("only git's record is left: `purlis worktree remove a b` clears it, and it is ahead"),
        [
            "purlis could not read this folder: only git's record is left, and it is ahead. Run \
          `git status` in it to see."
        ]
    );
    // Who owns it is the step for git's own refusal of another's folder, and only that: a
    // cause that names an owner for another reason is git's to explain.
    assert_eq!(
        read("detected dubious ownership in repository at /p/x"),
        [
            "purlis could not read this folder: detected dubious ownership in repository at \
          /p/x. Check who owns it."
        ]
    );
    assert_eq!(
        read("the code owners file is unreadable"),
        [
            "purlis could not read this folder: the code owners file is unreadable. Run `git \
          status` in it to see."
        ]
    );
}

#[test]
fn a_young_folder_names_the_day_it_was_cut() {
    // Cut at 23:00 on 2 Dec with a 24-hour grace: on 3 Dec it was not made today.
    let young = |until: &str| Facts {
        young: Some(Young {
            worked_in: true,
            until: until.parse().expect("a time"),
            restored: false,
        }),
        ..finished(Removal::Due)
    };
    assert_eq!(
        said_with(&young("2026-12-03T23:00:00Z"), &Limits::default(), &now()),
        ["Made on 2 Dec. purlis removes it after 24 hours, or once its work merges."]
    );
    assert_eq!(
        said_with(&young("2026-12-04T10:00:00Z"), &Limits::default(), &now()),
        ["Made today. purlis removes it after 24 hours, or once its work merges."]
    );
    let grace = |minutes: u64| Limits {
        grace: std::time::Duration::from_secs(minutes * 60),
        ..Limits::default()
    };
    assert_eq!(
        said_with(&young("2026-12-03T16:00:00Z"), &grace(60), &now()),
        ["Made today. purlis removes it after 1 hour, or once its work merges."]
    );
    assert_eq!(
        said_with(&young("2026-12-03T16:00:00Z"), &grace(90), &now()),
        ["Made today. purlis removes it after 90 minutes, or once its work merges."]
    );
}

#[test]
fn names_that_are_nothing_once_one_line_are_still_counted() {
    let uncommitted = |paths: &[&str]| {
        said_with(
            &not(NotFinished::Uncommitted(
                paths.iter().map(|p| (*p).to_owned()).collect(),
            )),
            &Limits::default(),
            &now(),
        )
    };
    assert_eq!(
        uncommitted(&["\u{200B}"]),
        ["Has uncommitted changes (1 file). Commit or discard them."]
    );
    assert_eq!(
        uncommitted(&["a.md", "\u{200B}", "b.md"]),
        ["Has uncommitted changes (`a.md`, `b.md`, and 1 more). Commit or discard them."]
    );
    assert_eq!(
        said_with(
            &kept(vec![Kept::Linked(vec!["repo · \u{2066}".to_owned()])]),
            &Limits::default(),
            &now()
        ),
        ["Other folders use files from it."]
    );
}

#[test]
fn a_chat_with_no_title_is_named_by_its_number_unquoted() {
    assert_eq!(
        held("chat 12").sentence(),
        "Chat 12 holds it. Close that chat, or mark the branch done."
    );
}

#[test]
fn a_system_s_or_git_s_cause_and_a_path_are_said_as_one_plain_line() {
    // `FailWhy::short` carries the system's or git's own text: several lines, bidi controls, and
    // git's record of a branch folder, which is said as what it is, never as its path.
    use crate::sweep::FailWhy;
    let failed =
        |why: FailWhy| said_with(&finished(Removal::Failed(why)), &Limits::default(), &now());
    assert_eq!(
        failed(FailWhy::Git(
            "error: unable to unlink\nhint: try again".to_owned()
        )),
        ["purlis could not remove it: git refused: error: unable to unlink hint: try again."]
    );
    assert_eq!(
        failed(FailWhy::NoPermission(
            "Permission denied \u{202e}x".to_owned()
        )),
        ["purlis could not remove it: purlis may not change it: Permission denied x."]
    );
    assert_eq!(
        failed(FailWhy::Git(
            "fatal: not a git repository: /p/.git/worktrees/fix".to_owned()
        )),
        [
            "purlis could not remove it: git refused: fatal: not a git repository: git's record \
          of it."
        ]
    );
    // A character that draws as nothing cannot hide git's record, and a Windows path is one too.
    assert_eq!(
        failed(FailWhy::Git(
            "fatal: in /p/.git/\u{200b}worktrees/fix".to_owned()
        )),
        ["purlis could not remove it: git refused: fatal: in git's record of it."]
    );
    assert_eq!(
        failed(FailWhy::Git(
            "fatal: in C:\\p\\.git\\worktrees\\fix".to_owned()
        )),
        ["purlis could not remove it: git refused: fatal: in git's record of it."]
    );
    assert_eq!(
        said_with(
            &not(NotFinished::Unread(
                "lost /p/.git/wor\u{200d}ktrees/fix".to_owned()
            )),
            &Limits::default(),
            &now()
        ),
        [
            "purlis could not read this folder: lost git's record of it. Run `git status` in it to \
          see."
        ]
    );
    let set_aside = |why: SetAsideWhy| {
        said_with(
            &finished(Removal::SetAside {
                why,
                path: "/trash/\u{202e}x\nb".to_owned(),
            }),
            &Limits::default(),
            &now(),
        )
    };
    assert_eq!(
        set_aside(SetAsideWhy::Unexpected),
        [
            "purlis kept this folder aside: it found it where it did not expect it. It is at \
          `/trash/x b`."
        ]
    );
    assert_eq!(
        set_aside(SetAsideWhy::CouldNotDelete(FailWhy::Git("a\nb".to_owned()))),
        [
            "purlis moved this folder aside and could not finish: git refused: a b. It is at \
          `/trash/x b`."
        ]
    );
}
