// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis's own records say of a held merge** (#10656): who pushed the head, and what the
//! chats said of it, read from two files of this machine alone; and what a change of them does to
//! a press the person has already begun.

use std::path::Path;
use std::time::Duration;

use purlis_core::forge::checks::{Checks, Ci, Required};
use purlis_core::forge::createdbranches::{self, CreatedBranch, HeadToMerge, Via};
use purlis_core::forge::pr::{HeadAt, HeadBranch};
use purlis_core::forge::proxy::MergeHeldBy;
use purlis_core::forge::requestvouch::{self, Verdict};
use purlis_core::mergehold::{
    Facts, Holds, LandAs, MergeKey, Recorded, Refreshed, Reread, Ruleset, Vouch, recorded,
};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const MOVED: &str = "fedcba9876543210fedcba9876543210fedcba98";
const HOST: &str = "github.com";
const PROJECT: &str = "project-one";
const REPO: u64 = 101;

/// Request 12 at [`HEAD`], from `topic` of its own repo into `main`.
fn at() -> HeadAt {
    HeadAt {
        sha: HEAD.to_owned(),
        base: "main".to_owned(),
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        squash: false,
        conflicts: false,
        from: Some(HeadBranch {
            repo_id: REPO,
            branch: "topic".to_owned(),
        }),
    }
}

fn read(root: &Path, at: &HeadAt) -> Recorded {
    read_where(root, at, &|_| true)
}

/// [`read`], where a *ready* of `counts`' chats alone counts.
fn read_where(root: &Path, at: &HeadAt, counts: &dyn Fn(&str) -> bool) -> Recorded {
    let judged = |head: &HeadToMerge<'_>| {
        requestvouch::at_merge(root, Some(PROJECT), head, &|v| counts(&v.chat))
    };
    recorded::read(root, Some(PROJECT), HOST, 12, at, Some(&judged))
}

/// Chat `chat` says `verdict` of request `request` into `base`, at [`HEAD`].
fn vouches(root: &Path, chat: &str, verdict: Verdict, request: u64, base: &str) {
    requestvouch::record(
        root,
        &requestvouch::Vouch {
            project_id: PROJECT.to_owned(),
            host: HOST.to_owned(),
            repo_id: REPO,
            branch: "topic".to_owned(),
            sha: HEAD.to_owned(),
            request,
            base_ref: base.to_owned(),
            chat: chat.to_owned(),
            verdict,
            at: "2026-12-28T00:00:00Z".to_owned(),
        },
    )
    .expect("recorded");
}

/// Chat `chat` of `project` moved `topic` to `tip`, by `via`.
fn pushes(root: &Path, project: &str, chat: &str, tip: &str, via: Via) {
    createdbranches::record_via(
        root,
        project,
        chat,
        &[CreatedBranch {
            host: HOST.to_owned(),
            repo: "o/r".to_owned(),
            repo_id: Some(REPO),
            branch: "topic".to_owned(),
            tip: tip.to_owned(),
            fast_forward_only: false,
        }],
        Some(via),
    )
    .expect("recorded");
}

#[test]
fn a_vouch_counts_for_its_own_request_and_base_and_a_not_ready_is_said_over_a_ready_one() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(read(root, &at()).vouch, Some(Vouch::Nobody));

    vouches(root, "chat-other-request", Verdict::Ready, 13, "main");
    vouches(root, "chat-other-base", Verdict::Ready, 12, "release");
    assert_eq!(read(root, &at()).vouch, Some(Vouch::Nobody));

    vouches(root, "chat-ready", Verdict::Ready, 12, "main");
    assert_eq!(
        read(root, &at()).vouch,
        Some(Vouch::Ready("chat-ready".to_owned()))
    );

    vouches(root, "chat-not", Verdict::NotReady, 12, "main");
    assert_eq!(
        read(root, &at()).vouch,
        Some(Vouch::NotReady("chat-not".to_owned()))
    );

    // Its later word on another request, or into another base, does not take this one back.
    vouches(root, "chat-not", Verdict::Ready, 13, "main");
    vouches(root, "chat-not", Verdict::Ready, 12, "release");
    assert_eq!(
        read(root, &at()).vouch,
        Some(Vouch::NotReady("chat-not".to_owned()))
    );

    let moved = HeadAt {
        sha: MOVED.to_owned(),
        ..at()
    };
    assert_eq!(read(root, &moved).vouch, Some(Vouch::Nobody));
}

/// While a hook may wait nothing judges a ready vouch, so the row says nothing of one, and says a
/// not ready at once.
#[test]
fn a_ready_vouch_is_said_only_once_it_is_judged_and_only_where_it_counts() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let unjudged = || recorded::read(root, Some(PROJECT), HOST, 12, &at(), None).vouch;
    assert_eq!(unjudged(), Some(Vouch::Nobody));

    vouches(root, "chat-ready", Verdict::Ready, 12, "main");
    assert_eq!(unjudged(), None);
    assert_eq!(
        read(root, &at()).vouch,
        Some(Vouch::Ready("chat-ready".to_owned()))
    );
    assert_eq!(
        read_where(root, &at(), &|_| false).vouch,
        Some(Vouch::Nobody)
    );

    vouches(root, "chat-not", Verdict::NotReady, 12, "main");
    assert_eq!(unjudged(), Some(Vouch::NotReady("chat-not".to_owned())));
}

#[test]
fn a_record_of_vouches_that_cannot_be_read_is_named_with_its_line_and_is_never_nobody() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    vouches(dir.path(), "chat-ready", Verdict::Ready, 12, "main");
    let file = requestvouch::file_in(dir.path());
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("not a line of it\n");
    std::fs::write(&file, text).unwrap();
    let unread = Some(Vouch::Unread {
        path: file,
        line: Some(2),
    });
    assert_eq!(read(dir.path(), &at()).vouch, unread);
    // A head in another repo, of which nothing is recorded, says so too.
    let fork = HeadAt { from: None, ..at() };
    assert_eq!(read(dir.path(), &fork).vouch, unread);
}

#[test]
fn the_chat_that_pushed_the_head_is_named_only_by_its_own_push_of_that_very_head() {
    purlis_core::unsteered!();
    let owner = |project: &str, tip: &str, via: Via| {
        let dir = tempfile::tempdir().unwrap();
        pushes(dir.path(), project, "chat-one", tip, via);
        read(dir.path(), &at()).owner
    };
    assert_eq!(
        owner(PROJECT, HEAD, Via::Route).as_deref(),
        Some("chat-one")
    );
    assert_eq!(owner(PROJECT, MOVED, Via::Route), None, "it moved since");
    assert_eq!(owner(PROJECT, HEAD, Via::Allow), None, "the person's Allow");
    assert_eq!(owner("project-two", HEAD, Via::Route), None);
    // A chat it was given to is the head's owner from then on (#10672).
    let dir = tempfile::tempdir().unwrap();
    pushes(dir.path(), PROJECT, "chat-one", HEAD, Via::Route);
    let given = createdbranches::Given {
        by: "chat-above".to_owned(),
        from: "chat-one".to_owned(),
    };
    let topic = CreatedBranch {
        host: HOST.to_owned(),
        repo: "o/r".to_owned(),
        repo_id: Some(REPO),
        branch: "topic".to_owned(),
        tip: HEAD.to_owned(),
        fast_forward_only: false,
    };
    createdbranches::record_give(dir.path(), PROJECT, "chat-two", &given, &topic).unwrap();
    let owner = read(dir.path(), &at()).owner;
    assert_eq!(owner.as_deref(), Some("chat-two"), "by the give");
    // A fork's head of the same branch name.
    let dir = tempfile::tempdir().unwrap();
    pushes(dir.path(), PROJECT, "chat-one", HEAD, Via::Route);
    assert_eq!(read(dir.path(), &HeadAt { from: None, ..at() }).owner, None);
}

/// The hook's wait is bounded: a record that is slow to open leaves the ask without it.
#[test]
fn records_read_too_late_are_not_waited_for() {
    purlis_core::unsteered!();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let late = recorded::in_time(
        move || {
            let _ = wait.recv();
            Recorded::default()
        },
        Duration::from_millis(10),
    );
    drop(go);
    assert_eq!(late, None);
    let said = Recorded {
        vouch: Some(Vouch::Nobody),
        ..Recorded::default()
    };
    let read = said.clone();
    assert_eq!(
        recorded::in_time(move || read, Duration::from_secs(60)),
        Some(said)
    );
}

fn key(head: &str) -> MergeKey {
    MergeKey {
        repo: "o/r".try_into().unwrap(),
        number: 12,
        head: head.try_into().unwrap(),
        base: "main".try_into().unwrap(),
    }
}

fn facts() -> Facts {
    Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: Checks {
            total: Some(1),
            ci: Ci::Passed,
            why: None,
            failed: Vec::new(),
            each: Vec::new(),
        },
        required: Required::Unnamed,
        ruleset: Ruleset::Protects,
        gaps: String::new(),
        approved_by: None,
        reviews_read: true,
        skips_checks: None,
        squash: false,
        read_at: 1_000,
    }
}

/// An ask of [`facts`] of which purlis says `said`, asked once more of where `asked`.
fn asked_with(said: Recorded, asked: bool) -> Holds {
    let holds = Holds::default();
    holds.raise(4, key(HEAD), facts(), 1_000);
    holds.records(4, &key(HEAD), said);
    if asked {
        holds
            .refresh(4, &key(HEAD), key(HEAD), facts(), Reread::AsksOnceMore)
            .expect("asked once more");
    }
    holds
}

fn vouched(vouch: Vouch) -> Recorded {
    Recorded {
        vouch: Some(vouch),
        ..Recorded::default()
    }
}

/// R-030, R-163: what the row says of the reason, the owner and the vouch is in the digest a press
/// hands back, and an ask nothing is recorded of has the facts' own.
#[test]
fn a_press_is_bound_to_all_the_row_says_of_the_merge() {
    purlis_core::unsteered!();
    let digest = |said: Recorded| asked_with(said, false).every()[0].digest();
    let bare = digest(Recorded::default());
    assert_eq!(bare, facts().digest(LandAs::Merge));
    let said = [
        Recorded {
            reason: Some(MergeHeldBy::MovedSince),
            ..Recorded::default()
        },
        Recorded {
            owner: Some("chat-one".to_owned()),
            ..vouched(Vouch::Nobody)
        },
        vouched(Vouch::Nobody),
        vouched(Vouch::Ready("chat-one".to_owned())),
        vouched(Vouch::NotReady("chat-one".to_owned())),
    ];
    let mut every: Vec<String> = said.into_iter().map(digest).chain([bare]).collect();
    every.sort();
    every.dedup();
    assert_eq!(every.len(), 6, "each is of its own");
}

#[test]
fn a_change_for_the_worse_after_the_first_press_asks_again_and_says_which() {
    purlis_core::unsteered!();
    let ready = || vouched(Vouch::Ready("chat-one".to_owned()));
    let unread = Vouch::Unread {
        path: "/cfg/vouches.jsonl".into(),
        line: Some(1),
    };
    let owned = |by: &str| Recorded {
        owner: Some(by.to_owned()),
        ..ready()
    };
    for (was, now, says) in [
        (
            ready(),
            vouched(Vouch::NotReady("chat-two".to_owned())),
            "a chat said not ready",
        ),
        (
            ready(),
            vouched(unread),
            "purlis can't read the vouches any more",
        ),
        (
            ready(),
            vouched(Vouch::Nobody),
            "the vouch for it no longer counts",
        ),
        (
            owned("chat-one"),
            owned("chat-two"),
            "purlis's record of who pushed the head changed",
        ),
    ] {
        let holds = asked_with(was, true);
        let before = holds.every().remove(0);
        assert!(before.asked, "{says}");

        assert!(holds.records(4, &key(HEAD), now), "{says}");

        let after = holds.every().remove(0);
        assert!(!after.asked, "{says}: the first press is void");
        assert_eq!(after.asking.changed.as_deref(), Some(says));
        assert_ne!(after.asking.question, before.asking.question, "{says}");
        assert!(!holds.shows(4, &key(HEAD), &before.digest()), "{says}");
    }
}

#[test]
fn a_change_for_the_better_or_a_late_read_keeps_the_question_and_the_row_drawn_before() {
    purlis_core::unsteered!();
    let holds = asked_with(vouched(Vouch::Nobody), true);
    let before = holds.every().remove(0);
    assert!(holds.records(4, &key(HEAD), vouched(Vouch::Ready("chat-one".to_owned()))));
    let after = holds.every().remove(0);
    assert!(after.asked);
    assert_eq!(after.asking.question, before.asking.question);
    assert!(holds.shows(4, &key(HEAD), &before.digest()));
    // A record that was not read in time says nothing new.
    assert!(!holds.records(4, &key(HEAD), Recorded::default()));
    assert_eq!(holds.every().remove(0).recorded, after.recorded);
}

/// R-165: a head none above its chat can vouch for is told the person in words of its own, naming
/// the chat that pushed it, and every other rule as its chat was told it.
#[test]
fn a_head_no_chat_above_can_vouch_for_is_the_persons_to_press_and_the_row_says_so() {
    purlis_core::unsteered!();
    let row = |reason: Option<MergeHeldBy>, owner: Option<&str>, name: Option<&str>| {
        let said = Recorded {
            reason,
            owner: owner.map(str::to_owned),
            ..vouched(Vouch::Nobody)
        };
        let mut one = asked_with(said, false).every().remove(0);
        one.names = name
            .map(|name| ("chat-one".to_owned(), name.to_owned()))
            .into_iter()
            .collect();
        one.reason()
    };
    let none_above = || Some(MergeHeldBy::NoneAbove { request: 12 });
    for (owner, name, who) in [
        (Some("chat-one"), Some("Fix the parser"), "`Fix the parser`"),
        (Some("chat-one"), None, "a chat that has closed"),
        (None, None, "this chat"),
    ] {
        assert_eq!(
            row(none_above(), owner, name),
            Some(format!(
                "No chat above {who} can vouch for it, so the merge is yours to press."
            ))
        );
    }
    assert_eq!(
        row(Some(MergeHeldBy::MovedSince), Some("chat-one"), None),
        Some(MergeHeldBy::MovedSince.said())
    );
    assert_eq!(row(None, Some("chat-one"), None), None);
}

/// A fresh ask is never said to have changed, whatever its first records say.
#[test]
fn the_first_records_of_an_ask_are_no_change_of_it() {
    purlis_core::unsteered!();
    let holds = asked_with(vouched(Vouch::NotReady("chat-one".to_owned())), false);
    assert_eq!(holds.every()[0].asking.changed, None);
}

/// What purlis said was of the head that is gone.
#[test]
fn an_ask_raised_again_at_a_moved_head_says_nothing_of_the_old_one() {
    purlis_core::unsteered!();
    let holds = asked_with(
        Recorded {
            reason: Some(MergeHeldBy::MovedSince),
            ..vouched(Vouch::Ready("chat-one".to_owned()))
        },
        true,
    );
    assert_eq!(
        holds.refresh(4, &key(HEAD), key(MOVED), facts(), Reread::Watches),
        Ok(Refreshed::Moved)
    );
    assert_eq!(holds.every()[0].recorded, Recorded::default());
}
