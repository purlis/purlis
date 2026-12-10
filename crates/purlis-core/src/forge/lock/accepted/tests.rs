// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::lock::{Actor, BypassMode, LockState, ProtectedRef};

fn api() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn bot() -> Gap {
    Gap::OtherBypassActor {
        ruleset: "protected branches".to_owned(),
        actor: Actor::Integration("release-bot".to_owned()),
        mode: BypassMode::Always,
    }
}

fn nightly() -> Gap {
    Gap::PublishingBranchOutside {
        branch: "nightly".to_owned(),
    }
}

#[test]
fn a_repo_with_no_accept_has_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(Acceptances::at(tmp.path()).read(&api()).unwrap(), []);
}

#[test]
fn an_accepted_gap_is_read_back_with_when_it_was_accepted() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store
        .accept(&api(), &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    assert_eq!(
        Acceptances::at(tmp.path()).read(&api()).unwrap(),
        [Accepted {
            gap: bot(),
            at: at("2026-12-10T12:00:00Z"),
        }]
    );
    assert_eq!(store.gaps(&api()).unwrap(), [bot()]);
}

#[test]
fn a_gap_accepted_again_keeps_its_first_time_and_another_is_added() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store
        .accept(&api(), &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    store
        .accept(&api(), &[bot(), nightly()], at("2026-12-11T09:00:00Z"))
        .unwrap();
    assert_eq!(
        store.read(&api()).unwrap(),
        [
            Accepted {
                gap: bot(),
                at: at("2026-12-10T12:00:00Z"),
            },
            Accepted {
                gap: nightly(),
                at: at("2026-12-11T09:00:00Z"),
            },
        ]
    );
}

#[test]
fn a_repos_acceptances_are_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    let web = Place::github("github.com", "acme/web").unwrap();
    store
        .accept(&api(), &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    assert_eq!(store.read(&web).unwrap(), []);

    // Another place's file under this place's name is no acceptance of this place.
    store
        .accept(&web, &[nightly()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    std::fs::rename(store.file_of(&web), store.file_of(&api())).unwrap();
    assert_eq!(store.read(&api()).unwrap(), []);
}

#[test]
fn a_withdrawn_acceptance_leaves_the_gap_open_again() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store.withdraw(&api()).unwrap();
    store
        .accept(&api(), &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    store.withdraw(&api()).unwrap();
    assert_eq!(store.read(&api()).unwrap(), []);
}

/// What the store is for: the gaps it holds are the ones [`crate::forge::lock::read`] takes, so
/// a repo whose every open gap the person accepted reads locked except them.
#[test]
fn the_gaps_held_turn_a_repo_not_locked_into_locked_except() {
    use crate::forge::lock::{
        Enforcement, Facts, Level, Protection, RefRules, Ruleset, SignIn, Target,
    };
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    let facts = Facts {
        repo: "acme/api".to_owned(),
        who_acts: SignIn {
            login: "the-person".to_owned(),
        },
        read: Ok(Protection {
            default_branch: "main".to_owned(),
            publishing_branches: vec![],
            rulesets: vec![
                Ruleset {
                    name: "branches".to_owned(),
                    level: Level::Repository,
                    target: Target::Branch,
                    enforcement: Enforcement::Active,
                    rules: RefRules::ALL,
                    include: vec!["~DEFAULT_BRANCH".to_owned()],
                    exclude: vec![],
                    bypass: Some(vec![]),
                },
                Ruleset {
                    name: "tags".to_owned(),
                    level: Level::Repository,
                    target: Target::Tag,
                    enforcement: Enforcement::Disabled,
                    rules: RefRules::ALL,
                    include: vec!["~ALL".to_owned()],
                    exclude: vec![],
                    bypass: Some(vec![]),
                },
            ],
            classic: vec![],
            sign_in_can_bypass: Some(false),
        }),
    };
    let LockState::NotLocked { open, .. } =
        crate::forge::lock::read(&facts, &store.gaps(&api()).unwrap()).state
    else {
        panic!("a disabled tag ruleset leaves the tags open");
    };
    assert!(open.contains(&Gap::NotEnforced {
        ruleset: "tags".to_owned(),
        enforcement: Enforcement::Disabled,
        uncovered: ProtectedRef::Tags,
    }));

    store
        .accept(&api(), &open, at("2026-12-10T12:00:00Z"))
        .unwrap();
    assert!(matches!(
        crate::forge::lock::read(&facts, &store.gaps(&api()).unwrap()).state,
        LockState::LockedExcept { .. }
    ));
}
