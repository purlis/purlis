// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The window's accept press (G12b, #7208): an accept writes the store and the row moves, a
//! withdrawal moves it back, a changed gap reads open again, and nothing is accepted for a repo
//! whose id the forge did not give.

use std::sync::Mutex;

use purlis_core::forge::lock::accepted::Acceptances;
use purlis_core::forge::lock::cache::LockCache;
use purlis_core::forge::lock::{
    Actor, Bypass, BypassMode, Enforcement, Facts, Level, Protection, RefRules, Ruleset, RulesetId,
    SignIn, Target,
};
use purlis_core::forge::{Account, Caller, Kind};
use purlis_core::work::cache::Place;

use super::*;
use crate::forgeroute::prod::NotServing;
use crate::lockshown::{LockGap, LockShownState};

/// The forge's id of the stand-in repo.
const REPO_ID: u64 = 4242;

/// A fake forge whose repo's write deploy keys can change, every key able to bypass the branch
/// ruleset; `None` keys is a read that failed.
struct Forge {
    keys: Mutex<Option<Vec<u64>>>,
}

impl Forge {
    fn with_keys(keys: &[u64]) -> Forge {
        Forge {
            keys: Mutex::new(Some(keys.to_vec())),
        }
    }

    fn failing() -> Forge {
        Forge {
            keys: Mutex::new(None),
        }
    }

    fn keys_now(&self, keys: &[u64]) {
        *self.keys.lock().expect("held") = Some(keys.to_vec());
    }
}

fn ruleset(target: Target, include: &str, bypass: Vec<Bypass>) -> Ruleset {
    Ruleset {
        id: RulesetId::Id(match target {
            Target::Branch => 101,
            Target::Tag => 102,
        }),
        name: "protected".to_owned(),
        level: Level::Repository,
        target,
        enforcement: Enforcement::Active,
        rules: RefRules::ALL,
        include: vec![include.to_owned()],
        exclude: vec![],
        bypass: Some(bypass),
    }
}

impl LockReads for Forge {
    fn facts(&self, served: &Served, _caller: &Caller) -> Facts {
        let read = match self.keys.lock().expect("held").clone() {
            None => Err("reading the rulesets: GitHub answered 502 Bad Gateway".to_owned()),
            Some(keys) => Ok(Protection {
                repo_id: REPO_ID,
                default_branch: "main".to_owned(),
                publishing_branches: vec![],
                rulesets: vec![
                    ruleset(
                        Target::Branch,
                        "~DEFAULT_BRANCH",
                        vec![Bypass {
                            actor: Actor::EveryDeployKey(keys),
                            mode: BypassMode::Always,
                        }],
                    ),
                    ruleset(Target::Tag, "~ALL", vec![]),
                ],
                classic: vec![],
                sign_in_can_bypass: Some(false),
                checks_bypassed: Vec::new(),
                checks_bypass_unsaid: Vec::new(),
                ci: None,
                roles_only: false,
                unread_group_rules: None,
                nested_tags_unconfirmed: false,
            }),
        };
        Facts {
            repo: served.path.clone(),
            who_acts: SignIn {
                login: "the-person".to_owned(),
                id: 1000001,
            },
            read,
            passing: false,
        }
    }
}

fn served() -> Served {
    Served {
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
        path: "acme/app".to_owned(),
        account: Ok(Account {
            kind: Kind::GitHub,
            host: "github.com".to_owned(),
            login: "the-person".to_owned(),
        }),
    }
}

fn stores(dir: &tempfile::TempDir) -> Stores {
    Stores {
        cache: LockCache::at(dir.path().join("cache")),
        accepted: Acceptances::at(dir.path().join("accepted")),
    }
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a time")
}

/// The first hour, and one past the cache's freshness, when the forge is read again.
const FIRST: &str = "2026-12-11T09:00:00Z";
const LATER: &str = "2026-12-11T11:00:00Z";

fn row(served: &[Served], stores: &Stores, forge: &Forge, now: &str) -> LockRow {
    let mut rows = lockshown::rows(served, stores, forge, at(now));
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows.remove(0)
}

fn pressing(row: &LockRow, gap: &LockGap) -> LockGapPressed {
    LockGapPressed {
        forge: row.forge,
        host: row.host.clone(),
        repo: row.repo.clone(),
        key: gap.key.clone(),
    }
}

fn place() -> Place {
    Place::github("github.com", "acme/app").expect("a place")
}

#[test]
fn an_accept_writes_the_store_the_row_reads_locked_with_gaps_accepted_and_a_withdraw_reverts_it() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let forge = Forge::with_keys(&[3]);
    let served = [served()];

    let before = row(&served, &stores, &forge, FIRST);
    assert_eq!(before.state, LockShownState::NotLocked);
    assert!(before.can_accept);
    let [gap] = before.gaps.as_slice() else {
        panic!("one open gap: {before:?}");
    };
    assert!(!gap.accepted && !gap.by_default);
    // The deploy-key gap names every write deploy key, how many today, and that a new one
    // reopens it (#9449).
    assert!(
        gap.says
            .contains("very write deploy key of this repo (1 today)"),
        "{}",
        gap.says
    );
    assert!(gap.says.contains("A new write deploy key reopens this."));

    pressed(
        &served,
        &stores,
        &forge,
        at(FIRST),
        &pressing(&before, gap),
        Press::Accept,
    )
    .expect("accepted");
    assert_eq!(
        stores.accepted.gaps(&place(), REPO_ID).expect("read").len(),
        1,
        "the store holds the acceptance"
    );
    let after = row(&served, &stores, &forge, FIRST);
    assert_eq!(after.state, LockShownState::LockedExcept);
    assert!(after.gaps.iter().all(|one| one.accepted), "{after:?}");

    pressed(
        &served,
        &stores,
        &forge,
        at(FIRST),
        &pressing(&after, &after.gaps[0]),
        Press::Withdraw,
    )
    .expect("withdrawn");
    assert_eq!(
        stores.accepted.gaps(&place(), REPO_ID).expect("read"),
        [],
        "the withdrawal leaves nothing accepted"
    );
    assert_eq!(
        row(&served, &stores, &forge, FIRST),
        before,
        "the row reads as it did before the accept"
    );
}

#[test]
fn another_write_deploy_key_reopens_an_accepted_gap_and_the_old_press_is_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let forge = Forge::with_keys(&[3]);
    let served = [served()];
    let first = row(&served, &stores, &forge, FIRST);
    let drawn = pressing(&first, &first.gaps[0]);
    pressed(&served, &stores, &forge, at(FIRST), &drawn, Press::Accept).expect("accepted");
    assert_eq!(
        row(&served, &stores, &forge, FIRST).state,
        LockShownState::LockedExcept
    );

    // A deploy key is added, and the lock is read again once the cache is stale.
    forge.keys_now(&[3, 5]);
    let reopened = row(&served, &stores, &forge, LATER);
    assert_eq!(reopened.state, LockShownState::NotLocked, "{reopened:?}");
    let open: Vec<&LockGap> = reopened.gaps.iter().filter(|one| !one.accepted).collect();
    assert_eq!(open.len(), 1, "{reopened:?}");
    assert!(open[0].says.contains("(2 today)"), "{}", open[0].says);
    assert_ne!(open[0].key, drawn.key, "a changed gap is another key");

    // A press drawn before the key was added names a gap that is not open now.
    assert_eq!(
        pressed(&served, &stores, &forge, at(LATER), &drawn, Press::Accept),
        Err(NOT_THE_GAP_NOW.to_owned())
    );
}

#[test]
fn no_accept_is_possible_for_a_repo_whose_id_was_not_read() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let forge = Forge::failing();
    let served = [served()];

    let shown = row(&served, &stores, &forge, FIRST);
    assert_eq!(shown.state, LockShownState::CannotRead);
    assert!(!shown.can_accept, "no accept is offered: {shown:?}");

    let named = LockGapPressed {
        forge: LockForge::GitHub,
        host: "github.com".to_owned(),
        repo: "acme/app".to_owned(),
        key: crate::lockshown::gap_key(&purlis_core::forge::lock::Gap::TagsNotLocked)
            .expect("a key"),
    };
    for press in [Press::Accept, Press::Withdraw] {
        assert_eq!(
            pressed(&served, &stores, &forge, at(FIRST), &named, press),
            Err(NO_REPO_ID.to_owned())
        );
    }
    assert!(
        !dir.path().join("accepted").exists(),
        "nothing is written for a repo with no id"
    );
}

#[test]
fn a_repo_no_chat_is_served_cannot_be_pressed() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let forge = Forge::with_keys(&[3]);
    let shown = row(&[served()], &stores, &forge, FIRST);
    let named = pressing(&shown, &shown.gaps[0]);

    let mut signed_out = served();
    signed_out.account = Err(NotServing::SignedOut);
    for served in [vec![], vec![signed_out]] {
        assert_eq!(
            pressed(&served, &stores, &forge, at(FIRST), &named, Press::Accept),
            Err(NOT_SERVED.to_owned())
        );
    }
    assert_eq!(stores.accepted.gaps(&place(), REPO_ID).expect("read"), []);
}

#[test]
fn an_open_gap_cannot_be_withdrawn_nor_an_accepted_one_accepted_again() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let forge = Forge::with_keys(&[3]);
    let served = [served()];
    let shown = row(&served, &stores, &forge, FIRST);
    let named = pressing(&shown, &shown.gaps[0]);

    assert_eq!(
        pressed(&served, &stores, &forge, at(FIRST), &named, Press::Withdraw),
        Err(NOT_THE_GAP_NOW.to_owned())
    );
    pressed(&served, &stores, &forge, at(FIRST), &named, Press::Accept).expect("accepted");
    assert_eq!(
        pressed(&served, &stores, &forge, at(FIRST), &named, Press::Accept),
        Err(NOT_THE_GAP_NOW.to_owned())
    );
}

/// **Every acceptance kept, listed, and Withdraw all** (#9507): an acceptance whose gap the lock
/// no longer reads (a deploy key added since) stays listed, marked so, and Withdraw all takes it
/// and every other acceptance of the repo away.
#[test]
fn an_acceptance_the_lock_no_longer_reads_is_listed_and_withdraw_all_takes_every_one_away() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let forge = Forge::with_keys(&[3]);
    let served = [served()];
    let first = row(&served, &stores, &forge, FIRST);
    assert_eq!(first.kept, [], "nothing is kept before an accept");
    let drawn = pressing(&first, &first.gaps[0]);
    pressed(&served, &stores, &forge, at(FIRST), &drawn, Press::Accept).expect("accepted");
    let accepted = row(&served, &stores, &forge, FIRST);
    let [kept] = accepted.kept.as_slice() else {
        panic!("one acceptance kept: {accepted:?}");
    };
    assert!(kept.current, "the lock reads its gap now: {kept:?}");
    assert_eq!(kept.at, FIRST);
    assert_eq!(kept.says, accepted.gaps[0].says);

    // A deploy key is added: the acceptance is of a gap the lock no longer reads.
    forge.keys_now(&[3, 5]);
    let reopened = row(&served, &stores, &forge, LATER);
    let [kept] = reopened.kept.as_slice() else {
        panic!("the old acceptance is still listed: {reopened:?}");
    };
    assert!(!kept.current, "{kept:?}");
    assert!(kept.says.contains("(1 today)"), "{}", kept.says);

    withdrawn_all(&served, &stores, &repo_pressed(&reopened)).expect("withdrawn");
    assert_eq!(stores.accepted.read(&place(), REPO_ID).expect("read"), []);
    assert_eq!(row(&served, &stores, &forge, LATER).kept, []);
}

#[test]
fn withdraw_all_is_refused_for_a_repo_no_chat_is_served() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let named = LockRepoPressed {
        forge: crate::lockshown::LockForge::GitHub,
        host: "github.com".to_owned(),
        repo: "acme/other".to_owned(),
    };
    assert_eq!(
        withdrawn_all(&[served()], &stores, &named),
        Err(NOT_SERVED.to_owned())
    );
}

fn repo_pressed(row: &LockRow) -> LockRepoPressed {
    LockRepoPressed {
        forge: row.forge,
        host: row.host.clone(),
        repo: row.repo.clone(),
    }
}
