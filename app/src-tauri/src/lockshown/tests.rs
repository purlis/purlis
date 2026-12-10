// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The lock row per repo (G12a, #7208): which repos have one, each state on each forge, and
//! when the forge is read again.

use std::sync::Mutex;

use purlis_core::forge::lock::{
    Bypass, Level, Protection, RefRules, Ruleset, SignIn, Target, cache::LastRead,
};

use super::*;

const PERSON: &str = "the-person";

/// A fake forge: answers `facts` for every repo, and counts what it was asked.
struct Answers {
    facts: Box<dyn Fn(&Served) -> Facts + Send + Sync>,
    asked: Mutex<Vec<(String, Caller)>>,
}

impl Answers {
    fn with(facts: impl Fn(&Served) -> Facts + Send + Sync + 'static) -> Answers {
        Answers {
            facts: Box::new(facts),
            asked: Mutex::new(Vec::new()),
        }
    }

    fn asked(&self) -> Vec<String> {
        lock_held(&self.asked)
            .iter()
            .map(|(path, _)| path.clone())
            .collect()
    }
}

impl LockReads for Answers {
    fn facts(&self, served: &Served, caller: &Caller) -> Facts {
        lock_held(&self.asked).push((served.path.clone(), caller.clone()));
        (self.facts)(served)
    }
}

fn lock_held<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn served(kind: Kind, path: &str) -> Served {
    let host = match kind {
        Kind::GitHub => "github.com",
        Kind::GitLab => "gitlab.com",
    };
    Served {
        kind,
        host: host.to_owned(),
        path: path.to_owned(),
        account: Account {
            kind,
            host: host.to_owned(),
            login: PERSON.to_owned(),
        },
    }
}

fn stores(dir: &tempfile::TempDir) -> Stores {
    Stores {
        cache: LockCache::at(dir.path().join("cache")),
        accepted: Acceptances::at(dir.path().join("accepted")),
    }
}

fn ruleset(name: &str, target: Target, include: &str, bypass: Vec<Bypass>) -> Ruleset {
    Ruleset {
        name: name.to_owned(),
        level: Level::Repository,
        target,
        enforcement: Enforcement::Active,
        rules: RefRules::ALL,
        include: vec![include.to_owned()],
        exclude: vec![],
        bypass: Some(bypass),
    }
}

/// The default branch and every tag held still against everyone but `bypass`.
fn protected(bypass: Vec<Bypass>, sign_in_can_bypass: Option<bool>) -> Protection {
    Protection {
        default_branch: "main".to_owned(),
        publishing_branches: vec![],
        rulesets: vec![
            ruleset(
                "branches",
                Target::Branch,
                "~DEFAULT_BRANCH",
                bypass.clone(),
            ),
            ruleset("tags", Target::Tag, "~ALL", bypass),
        ],
        classic: vec![],
        sign_in_can_bypass,
    }
}

fn facts_of(served: &Served, read: Result<Protection, String>) -> Facts {
    Facts {
        repo: served.path.clone(),
        who_acts: SignIn {
            login: PERSON.to_owned(),
        },
        read,
    }
}

/// No one may bypass: locked.
fn locked(served: &Served) -> Facts {
    facts_of(served, Ok(protected(vec![], Some(false))))
}

/// The person may bypass, by merging: locked except that, accepted by default.
fn the_person_bypasses(served: &Served) -> Facts {
    let person = Bypass {
        actor: Actor::User(PERSON.to_owned()),
        mode: BypassMode::PullRequest,
    };
    facts_of(served, Ok(protected(vec![person], Some(true))))
}

/// Tags held by no rule: not locked.
fn tags_open(served: &Served) -> Facts {
    let mut protection = protected(vec![], Some(false));
    protection
        .rulesets
        .retain(|one| one.target == Target::Branch);
    facts_of(served, Ok(protection))
}

fn refused(served: &Served) -> Facts {
    let why = match served.kind {
        Kind::GitLab => "reading the protected tags of acme/app: GitLab answered 403 Forbidden",
        Kind::GitHub => "reading ruleset 7 of acme/app: GitHub answered 404 Not Found",
    };
    facts_of(served, Err(why.to_owned()))
}

const NOW: &str = "2026-12-10T12:00:00Z";

fn now() -> Timestamp {
    NOW.parse().expect("a time")
}

fn one_row(kind: Kind, facts: impl Fn(&Served) -> Facts + Send + Sync + 'static) -> LockRow {
    let dir = tempfile::tempdir().expect("a folder");
    let answers = Answers::with(facts);
    let mut rows = rows(&[served(kind, "acme/app")], &stores(&dir), &answers, now());
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows.remove(0)
}

const BOTH: [Kind; 2] = [Kind::GitHub, Kind::GitLab];

#[test]
fn a_repo_with_no_chat_shows_no_lock_row() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    // The cache holds a read of a repo no route serves now, as it would after its last chat.
    let gone = served(Kind::GitHub, "acme/gone");
    let place = place_of(&gone).expect("a place");
    stores
        .cache
        .write(
            &place,
            &LastRead {
                read_at: now(),
                facts: locked(&gone),
            },
        )
        .expect("kept");
    let answers = Answers::with(locked);

    let none = rows(&[], &stores, &answers, now());
    let one = rows(
        &[served(Kind::GitLab, "acme/app")],
        &stores,
        &answers,
        now(),
    );

    assert!(none.is_empty(), "{none:?}");
    assert_eq!(
        one.iter().map(|row| row.repo.as_str()).collect::<Vec<_>>(),
        ["acme/app"]
    );
    assert_eq!(
        answers.asked(),
        ["acme/app"],
        "a repo no chat works in is never read"
    );
}

#[test]
fn a_repo_held_still_against_everyone_reads_locked_on_both_forges() {
    for kind in BOTH {
        let row = one_row(kind, locked);

        assert_eq!(row.state, LockShownState::Locked, "{kind:?}");
        assert!(row.gaps.is_empty(), "{row:?}");
        assert_eq!(row.why, None);
        assert_eq!(row.who_acts, PERSON);
        assert_eq!(row.read_at, NOW);
    }
}

#[test]
fn a_repo_the_person_can_bypass_reads_locked_except_with_the_bypass_named_on_both_forges() {
    for kind in BOTH {
        let row = one_row(kind, the_person_bypasses);

        assert_eq!(row.state, LockShownState::LockedExcept, "{kind:?}");
        assert_eq!(row.gaps.len(), 1, "{row:?}");
        assert!(row.gaps[0].accepted);
        assert!(
            row.gaps[0]
                .says
                .contains("Your sign-in can bypass the protection"),
            "{}",
            row.gaps[0].says
        );
        assert!(
            row.gaps[0].says.contains("your press"),
            "{}",
            row.gaps[0].says
        );
    }
}

#[test]
fn a_repo_with_an_open_gap_reads_not_locked_in_its_forges_words() {
    for (kind, noun) in [(Kind::GitHub, "ruleset"), (Kind::GitLab, "protection rule")] {
        let row = one_row(kind, tags_open);

        assert_eq!(row.state, LockShownState::NotLocked, "{kind:?}");
        assert_eq!(
            row.gaps,
            [LockGap {
                says: format!("No active {noun} protects every tag."),
                accepted: false,
            }]
        );
    }
}

#[test]
fn a_gitlab_sign_in_refused_the_protected_tags_cannot_read_and_says_only_a_maintainer_may() {
    let row = one_row(Kind::GitLab, refused);

    assert_eq!(row.state, LockShownState::CannotRead);
    assert_eq!(row.forge, LockForge::GitLab);
    let why = row.why.expect("why");
    assert!(
        why.starts_with("GitLab shows a project's protected tags only to a Maintainer"),
        "{why}"
    );
    assert!(why.contains("403 Forbidden"), "{why}");
}

#[test]
fn a_github_sign_in_refused_a_ruleset_cannot_read_and_says_who_may() {
    let row = one_row(Kind::GitHub, refused);

    assert_eq!(row.state, LockShownState::CannotRead);
    assert_eq!(row.forge, LockForge::GitHub);
    let why = row.why.expect("why");
    assert!(
        why.starts_with("GitHub shows a ruleset's bypass list only to someone who can edit it"),
        "{why}"
    );
    assert!(row.gaps.is_empty());
}

#[test]
fn a_failure_with_no_known_cause_says_the_forges_own_reason() {
    let row = one_row(Kind::GitLab, |one| {
        facts_of(
            one,
            Err("reading acme/app: the forge did not answer".to_owned()),
        )
    });

    assert_eq!(
        row.why.as_deref(),
        Some(
            "purlis could not read this repo's protection: reading acme/app: the forge did not answer."
        )
    );
}

#[test]
fn the_residuals_are_shown_in_each_forges_words() {
    let github = one_row(Kind::GitHub, locked);
    let gitlab = one_row(Kind::GitLab, locked);

    assert_eq!(github.residuals.len(), lock::RESIDUALS.len());
    assert!(
        github
            .residuals
            .iter()
            .any(|one| one.contains("pull request"))
    );
    assert!(
        gitlab
            .residuals
            .iter()
            .any(|one| one.contains("merge request"))
    );
    assert!(
        !gitlab
            .residuals
            .iter()
            .any(|one| one.contains("pull request"))
    );
}

#[test]
fn a_gap_the_person_accepted_moves_the_row_to_locked_except() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let repo = served(Kind::GitLab, "acme/app");
    stores
        .accepted
        .accept(
            &place_of(&repo).expect("a place"),
            &[Gap::TagsNotLocked],
            now(),
        )
        .expect("accepted");

    let row = rows(&[repo], &stores, &Answers::with(tags_open), now()).remove(0);

    assert_eq!(row.state, LockShownState::LockedExcept);
    assert!(row.gaps.iter().all(|gap| gap.accepted), "{row:?}");
}

#[test]
fn a_fresh_read_answers_from_the_cache_and_a_stale_one_reads_the_forge_again_and_keeps_it() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let repo = [served(Kind::GitHub, "acme/app")];
    let first = Answers::with(locked);
    rows(&repo, &stores, &first, now());
    assert_eq!(
        first.asked(),
        ["acme/app"],
        "a repo with no cache entry is read"
    );

    let soon = Answers::with(tags_open);
    let later = now() + jiff::SignedDuration::from_mins(59);
    let row = rows(&repo, &stores, &soon, later).remove(0);
    assert!(soon.asked().is_empty(), "a fresh entry answers");
    assert_eq!(row.state, LockShownState::Locked);
    assert_eq!(row.read_at, NOW);

    let stale = Answers::with(tags_open);
    let past = now() + jiff::SignedDuration::from_mins(61);
    let row = rows(&repo, &stores, &stale, past).remove(0);
    assert_eq!(stale.asked(), ["acme/app"], "a stale entry is read again");
    assert_eq!(row.state, LockShownState::NotLocked);
    let kept = stores
        .cache
        .read(&place_of(&repo[0]).expect("a place"))
        .expect("read")
        .expect("kept");
    assert_eq!(kept.read_at, past, "the new read is kept");
}

#[test]
fn a_failed_read_is_tried_again_sooner_than_a_good_one() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let repo = [served(Kind::GitLab, "acme/app")];
    rows(&repo, &stores, &Answers::with(refused), now());

    let again = Answers::with(locked);
    let row = rows(
        &repo,
        &stores,
        &again,
        now() + jiff::SignedDuration::from_mins(6),
    )
    .remove(0);

    assert_eq!(again.asked(), ["acme/app"]);
    assert_eq!(row.state, LockShownState::Locked);
}

#[test]
fn a_read_as_another_sign_in_is_read_again_as_the_one_serving_now() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let mut repo = served(Kind::GitHub, "acme/app");
    rows(
        std::slice::from_ref(&repo),
        &stores,
        &Answers::with(locked),
        now(),
    );
    repo.account.login = "another-login".to_owned();

    let again = Answers::with(locked);
    rows(&[repo], &stores, &again, now());

    assert_eq!(again.asked(), ["acme/app"]);
}

#[test]
fn each_read_is_the_windows_as_the_serving_account_in_the_background() {
    let dir = tempfile::tempdir().expect("a folder");
    let answers = Answers::with(locked);
    let repo = served(Kind::GitLab, "acme/app");

    rows(std::slice::from_ref(&repo), &stores(&dir), &answers, now());

    let asked = lock_held(&answers.asked);
    let (_, caller) = asked.first().expect("asked");
    let expected = Caller::window()
        .as_account(repo.account.clone())
        .background();
    assert_eq!(caller, &expected);
}

#[test]
fn a_repo_served_for_two_clones_has_one_row() {
    let dir = tempfile::tempdir().expect("a folder");
    let answers = Answers::with(locked);
    let repo = served(Kind::GitHub, "acme/app");

    let rows = rows(&[repo.clone(), repo], &stores(&dir), &answers, now());

    assert_eq!(rows.len(), 1);
    assert_eq!(answers.asked(), ["acme/app"]);
}
