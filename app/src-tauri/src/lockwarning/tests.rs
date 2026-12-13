// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The lock warning (G12b, #7208): once per repo per day, across a restart, only for a repo that
//! reads not locked, and taken down on the pane once the repo reads locked.

use std::sync::{Arc, Mutex};

use crate::lockshown::LockGap;
use crate::planes::PlaneId;
use crate::stuck::{ChatNoticed, Noticed};

use super::*;

fn gap(says: &str, accepted: bool) -> LockGap {
    LockGap {
        says: says.to_owned(),
        accepted,
        by_default: false,
        key: format!("key of {says}"),
    }
}

fn row(repo: &str, state: LockShownState, gaps: Vec<LockGap>) -> LockRow {
    LockRow {
        forge: LockForge::GitHub,
        host: "github.com".to_owned(),
        repo: repo.to_owned(),
        who_acts: Some("the-person".to_owned()),
        state,
        person_can_bypass: false,
        gaps,
        residuals: vec![],
        why: None,
        read_at: Some("2026-12-11T09:00:00Z".to_owned()),
        can_accept: true,
        kept: vec![],
    }
}

fn open(repo: &str) -> LockRow {
    row(
        repo,
        LockShownState::NotLocked,
        vec![
            gap("No active ruleset protects every tag.", false),
            gap(
                "The app with id 15 can bypass the ruleset main at any time.",
                true,
            ),
        ],
    )
}

fn day(text: &str) -> Date {
    text.parse().expect("a day")
}

fn seen(repo: &str) -> LockWarningSeen {
    LockWarningSeen {
        forge: LockForge::GitHub,
        host: "github.com".to_owned(),
        repo: repo.to_owned(),
    }
}

#[test]
fn a_warning_seen_once_is_not_a_notice_again_that_day_even_after_a_restart() {
    let dir = tempfile::tempdir().expect("a folder");
    let warned = Warned::at(dir.path());
    let rows = [open("acme/api"), open("acme/web")];

    let first = unlocked_of(&rows, Some(&warned), day("2026-12-11"));
    assert_eq!(
        first.iter().map(|one| one.warn).collect::<Vec<_>>(),
        [true, true],
        "each repo is warned of until its warning is seen that day"
    );
    // Only its open gaps are said, with their keys for the accept press.
    assert_eq!(
        first[0].open,
        [gap("No active ruleset protects every tag.", false)]
    );

    // The window drew acme/api's Notice in a pane in sight.
    kept_seen(Some(&warned), &seen("acme/api"), day("2026-12-11")).expect("kept");

    // Another chat is given a route to them the same day, after the app restarted.
    let again = unlocked_of(&rows, Some(&Warned::at(dir.path())), day("2026-12-11"));
    assert_eq!(
        again.iter().map(|one| one.warn).collect::<Vec<_>>(),
        [false, true],
        "the repo seen is not a Notice again that day; the pane head still says it"
    );
    assert_eq!(again.len(), 2);

    let next = unlocked_of(&rows[..1], Some(&warned), day("2026-12-12"));
    assert!(next[0].warn, "the next day warns again");
}

#[test]
fn a_warning_seen_with_no_store_is_refused_and_still_warns() {
    assert!(kept_seen(None, &seen("acme/api"), day("2026-12-11")).is_err());
}

#[test]
fn a_repo_locked_or_locked_but_for_gaps_accepted_is_never_warned_of() {
    let dir = tempfile::tempdir().expect("a folder");
    let warned = Warned::at(dir.path());
    let rows = [
        row("acme/a", LockShownState::Locked, vec![]),
        row(
            "acme/b",
            LockShownState::LockedExcept,
            vec![gap("No active ruleset protects every tag.", true)],
        ),
        row("acme/c", LockShownState::CannotRead, vec![]),
        row("acme/d", LockShownState::NotRead, vec![]),
    ];
    assert_eq!(unlocked_of(&rows, Some(&warned), day("2026-12-11")), []);
    assert_eq!(
        std::fs::read_dir(dir.path()).expect("the folder").count(),
        0,
        "nothing is kept for a repo never warned of"
    );
}

#[test]
fn a_warning_that_cannot_be_kept_is_still_given() {
    let warn = unlocked_of(&[open("acme/api")], None, day("2026-12-11"));
    assert!(warn[0].warn);
}

#[test]
fn the_runs_repos_are_matched_by_host_without_its_port_and_by_path() {
    let served = |host: &str, path: &str| Served {
        kind: purlis_core::forge::Kind::GitLab,
        host: host.to_owned(),
        path: path.to_owned(),
        account: Err(crate::forgeroute::prod::NotServing::Unchosen),
    };
    let given = [("git.example.test".to_owned(), "Group/App".to_owned())];
    assert!(given_to_the_run(
        &served("git.example.test:8443", "group/app"),
        &given
    ));
    assert!(!given_to_the_run(
        &served("git.example.test", "group/other"),
        &given
    ));
    assert!(!given_to_the_run(
        &served("other.example.test", "group/app"),
        &given
    ));
}

fn noticed() -> (Arc<Noticed>, Arc<Mutex<Vec<ChatNoticed>>>) {
    let told = Arc::new(Mutex::new(Vec::new()));
    let noticed = Arc::new(Noticed::new(PlaneId::for_tests(std::path::Path::new("/p"))));
    let tell = told.clone();
    noticed.held_as(
        std::sync::Weak::new(),
        Arc::new(move |one| tell.lock().expect("held").push(one)),
    );
    (noticed, told)
}

fn last_unlocked(told: &Mutex<Vec<ChatNoticed>>, chat: u32) -> Vec<RepoUnlocked> {
    told.lock()
        .expect("held")
        .iter()
        .rev()
        .find(|one| one.session == chat)
        .map(|one| one.unlocked.clone())
        .unwrap_or_default()
}

#[test]
fn a_repo_that_reads_locked_after_a_press_is_taken_down_on_every_pane_and_another_stays() {
    let dir = tempfile::tempdir().expect("a folder");
    let (noticed, told) = noticed();
    let found = unlocked_of(
        &[open("acme/api"), open("acme/web")],
        Some(&Warned::at(dir.path())),
        day("2026-12-11"),
    );
    noticed.lock_open(1, found.clone());
    noticed.lock_open(2, found[..1].to_vec());
    assert_eq!(last_unlocked(&told, 1).len(), 2);

    // The person accepted acme/api's gap: it reads locked but for that.
    let mut accepted = open("acme/api");
    accepted.state = LockShownState::LockedExcept;
    for one in &mut accepted.gaps {
        one.accepted = true;
    }
    noticed.lock_now(&accepted);
    assert_eq!(
        last_unlocked(&told, 1)
            .iter()
            .map(|one| one.repo.as_str())
            .collect::<Vec<_>>(),
        ["acme/web"]
    );
    assert_eq!(last_unlocked(&told, 2), []);

    // A withdrawal reads it open again, but a chat is warned only when a route is given.
    noticed.lock_now(&open("acme/api"));
    assert_eq!(last_unlocked(&told, 2), []);
}

/// Ruling of 2026-12-11 (#9506): the day's warning is used up only by the window, once the Notice
/// was drawn in a visible pane or dismissed. A chat that closed while its locks were read, or one a
/// chat started that nobody looked at, leaves it for the next chat.
#[test]
fn a_chat_whose_notice_was_never_shown_does_not_use_up_the_day() {
    let dir = tempfile::tempdir().expect("a folder");
    let rows = [open("acme/api")];

    // A task a chat dispatched is given the route first, then closes before any pane drew it.
    let task = unlocked_of(&rows, Some(&Warned::at(dir.path())), day("2026-12-11"));
    assert!(task[0].warn);

    // The person's own chat, later that day, is still warned.
    let person = unlocked_of(&rows, Some(&Warned::at(dir.path())), day("2026-12-11"));
    assert!(
        person[0].warn,
        "a warning no pane drew does not use up the repo's day"
    );
    assert_eq!(
        std::fs::read_dir(dir.path()).expect("the folder").count(),
        0,
        "being given a route keeps nothing"
    );
}

/// A run restarted on the same session (the owed restart) is given the route again: the Notice its
/// pane holds stays until the chat closes or the repo reads locked.
#[test]
fn a_restart_on_the_same_session_keeps_its_notice() {
    let (noticed, told) = noticed();
    let mut first = unlocked_of(&[open("acme/api")], None, day("2026-12-11"));
    first[0].warn = true;
    noticed.lock_open(1, first.clone());

    // The restart reads the repo open again; the day was used up meanwhile, by its own pane.
    let mut again = first;
    again[0].warn = false;
    noticed.lock_open(1, again);
    assert!(
        last_unlocked(&told, 1)[0].warn,
        "a restart does not take the chat's Notice down"
    );

    // Once the repo reads locked it goes; read open again later, it is warned of anew.
    let mut locked = open("acme/api");
    locked.state = LockShownState::Locked;
    noticed.lock_now(&locked);
    assert_eq!(last_unlocked(&told, 1), []);
    let mut later = unlocked_of(&[open("acme/api")], None, day("2026-12-11"));
    later[0].warn = false;
    noticed.lock_open(1, later);
    assert!(!last_unlocked(&told, 1)[0].warn);
}

fn unread(repo: &str, state: LockShownState, why: &str) -> LockRow {
    LockRow {
        why: Some(why.to_owned()),
        read_at: None,
        can_accept: false,
        ..row(repo, state, vec![])
    }
}

const NOT_ADMIN: &str = "GitHub shows a ruleset's bypass list only to someone who can edit it, \
     and your sign-in cannot here.";

/// **'Lock not read' on the pane head** (#9507): a person who is no admin of a repo reads 'cannot
/// read' on it, so no warning fires; the chat is told which repos of its route were not read, and
/// why, so silence never reads as locked.
#[test]
fn a_repo_whose_lock_was_not_read_is_told_with_why_and_a_read_one_is_not() {
    let rows = [
        row("acme/a", LockShownState::Locked, vec![]),
        unread("acme/c", LockShownState::CannotRead, NOT_ADMIN),
        unread(
            "acme/d",
            LockShownState::NotRead,
            "No GitHub account is chosen.",
        ),
        open("acme/e"),
    ];
    assert_eq!(
        unread_of(&rows),
        [
            RepoLockUnread {
                forge: LockForge::GitHub,
                host: "github.com".to_owned(),
                repo: "acme/c".to_owned(),
                why: NOT_ADMIN.to_owned(),
            },
            RepoLockUnread {
                forge: LockForge::GitHub,
                host: "github.com".to_owned(),
                repo: "acme/d".to_owned(),
                why: "No GitHub account is chosen.".to_owned(),
            },
        ]
    );
}

fn last_unread(told: &Mutex<Vec<ChatNoticed>>, chat: u32) -> Vec<RepoLockUnread> {
    told.lock()
        .expect("held")
        .iter()
        .rev()
        .find(|one| one.session == chat)
        .map(|one| one.lock_unread.clone())
        .unwrap_or_default()
}

/// The pane head says it for as long as the chat is open, until the repo is read: read open, it
/// says that instead; read locked, nothing.
#[test]
fn a_chat_told_a_repo_was_not_read_keeps_it_until_the_repo_reads() {
    let (noticed, told) = noticed();
    let not_read = unread_of(&[
        unread("acme/api", LockShownState::CannotRead, NOT_ADMIN),
        unread("acme/web", LockShownState::CannotRead, NOT_ADMIN),
    ]);
    noticed.lock_unread(1, not_read.clone());
    noticed.lock_unread(2, not_read[1..].to_vec());
    assert_eq!(last_unread(&told, 1), not_read);

    // acme/api reads open now, after a press in Settings: the chat says it is not fully locked.
    noticed.lock_now(&open("acme/api"));
    assert_eq!(last_unread(&told, 1), not_read[1..]);
    let unlocked = last_unlocked(&told, 1);
    assert_eq!(
        unlocked
            .iter()
            .map(|one| one.repo.as_str())
            .collect::<Vec<_>>(),
        ["acme/api"]
    );
    assert!(!unlocked[0].warn, "a Notice comes only with a route");

    // acme/web reads locked: neither chat says anything of it.
    noticed.lock_now(&row("acme/web", LockShownState::Locked, vec![]));
    assert_eq!(last_unread(&told, 1), []);
    assert_eq!(last_unread(&told, 2), []);
    assert_eq!(last_unlocked(&told, 2), []);
}
