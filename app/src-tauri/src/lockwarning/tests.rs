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

#[test]
fn the_warning_fires_once_per_repo_per_day_and_across_a_restart() {
    let dir = tempfile::tempdir().expect("a folder");
    let warned = Warned::at(dir.path());
    let rows = [open("acme/api"), open("acme/web")];

    let first = unlocked_of(&rows, Some(&warned), day("2026-12-11"));
    assert_eq!(
        first.iter().map(|one| one.warn).collect::<Vec<_>>(),
        [true, true],
        "each repo is warned of the first time that day"
    );
    // Only its open gaps are said, with their keys for the accept press.
    assert_eq!(
        first[0].open,
        [gap("No active ruleset protects every tag.", false)]
    );

    // Another chat is given a route to them the same day, after the app restarted.
    let again = unlocked_of(&rows, Some(&Warned::at(dir.path())), day("2026-12-11"));
    assert_eq!(
        again.iter().map(|one| one.warn).collect::<Vec<_>>(),
        [false, false],
        "the same day warns of neither again; the pane head still says them"
    );
    assert_eq!(again.len(), 2);

    let next = unlocked_of(&rows[..1], Some(&warned), day("2026-12-12"));
    assert!(next[0].warn, "the next day warns again");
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
