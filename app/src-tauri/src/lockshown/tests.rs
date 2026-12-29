// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The lock row per repo (G12a, #7208): which repos have one, each state on each forge, and
//! when the forge is read again.

use std::sync::Mutex;

use purlis_core::forge::lock::{
    Bypass, ClassicList, Covers, Level, Named, Protection, RefRules, Ruleset, RulesetId, SignIn,
    Target, accepted::Accepted, cache::LastRead,
};

use super::*;

const PERSON: &str = "the-person";

/// The forge's id of the person's sign-in, by which a bypass list names the person.
const PERSON_ID: u64 = 1000001;

/// The forge's id of the stand-in repo.
const REPO_ID: u64 = 4242;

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
        account: Ok(Account {
            kind,
            host: host.to_owned(),
            login: PERSON.to_owned(),
        }),
    }
}

fn account_of(served: &Served) -> Account {
    served.account.clone().expect("an account serves it")
}

fn stores(dir: &tempfile::TempDir) -> Stores {
    Stores {
        cache: LockCache::at(dir.path().join("cache")),
        accepted: Acceptances::at(dir.path().join("accepted")),
    }
}

/// **The person's acceptance of `gaps` for `place`, the repo `repo_id`**, as the store keeps it,
/// seeded through the store's test-only writer: the window's accept press is the store's one
/// writer, and a test is none (`lock_acceptances_are_written_by_the_window_alone`).
fn seed_accepted(stores: &Stores, place: &Place, repo_id: u64, gaps: &[Gap]) {
    let accepted: Vec<Accepted> = gaps
        .iter()
        .map(|gap| Accepted {
            gap: gap.clone(),
            at: now(),
        })
        .collect();
    stores
        .accepted
        .seed(place, repo_id, accepted)
        .expect("seeded");
    assert_eq!(
        stores.accepted.gaps(place, repo_id).expect("read"),
        gaps,
        "the store reads the seeded file as its own"
    );
}

fn ruleset(name: &str, target: Target, include: &str, bypass: Vec<Bypass>) -> Ruleset {
    Ruleset {
        id: RulesetId::Id(match target {
            Target::Branch => 101,
            Target::Tag => 102,
        }),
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
        repo_id: REPO_ID,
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
        checks_bypassed: Vec::new(),
        checks_bypass_unsaid: Vec::new(),
        ci: None,
        roles_only: false,
        unread_group_rules: None,
        nested_tags_unconfirmed: false,
    }
}

fn facts_of(served: &Served, read: Result<Protection, String>) -> Facts {
    Facts {
        repo: served.path.clone(),
        who_acts: SignIn {
            login: PERSON.to_owned(),
            id: PERSON_ID,
        },
        read,
        passing: false,
    }
}

/// No one may bypass: locked.
fn locked(served: &Served) -> Facts {
    facts_of(served, Ok(protected(vec![], Some(false))))
}

/// The person may bypass, by merging: locked except that, accepted by default.
fn the_person_bypasses(served: &Served) -> Facts {
    let person = Bypass {
        actor: Actor::User(named(PERSON_ID, PERSON)),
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
        assert_eq!(row.who_acts.as_deref(), Some(PERSON));
        assert_eq!(row.read_at.as_deref(), Some(NOW));
        assert!(!row.person_can_bypass);
    }
}

#[test]
fn a_repo_the_person_can_bypass_reads_locked_except_with_the_bypass_named_on_both_forges() {
    for kind in BOTH {
        let row = one_row(kind, the_person_bypasses);

        assert_eq!(row.state, LockShownState::LockedExcept, "{kind:?}");
        assert!(row.person_can_bypass, "{row:?}");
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
                by_default: false,
                key: gap_key(&Gap::TagsNotLocked).expect("a key"),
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

    // GitHub's CI route is not read, and its lock says so (#7214).
    assert_eq!(github.residuals.len(), lock::RESIDUALS.len() + 1);
    assert!(
        github
            .residuals
            .iter()
            .any(|one| one.contains("a workflow on a chat's branch reaches"))
    );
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
    seed_accepted(
        &stores,
        &place_of(&repo).expect("a place"),
        REPO_ID,
        &[Gap::TagsNotLocked],
    );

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
    assert_eq!(row.read_at.as_deref(), Some(NOW));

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
    if let Ok(account) = &mut repo.account {
        account.login = "another-login".to_owned();
    }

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
    let expected = Caller::window().as_account(account_of(&repo)).background();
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

fn not_served(kind: Kind, path: &str, not: NotServing) -> Served {
    Served {
        account: Err(not),
        ..served(kind, path)
    }
}

#[test]
fn a_repo_no_account_serves_has_a_row_that_says_why_and_is_never_read() {
    for kind in BOTH {
        for (not, says) in [
            (NotServing::Unchosen, "account is chosen for this repo"),
            (NotServing::SignedOut, "is signed out"),
            (
                NotServing::ApplicationChanged,
                "through another application",
            ),
            (NotServing::NotAdmitted, "its clone is not one you trusted"),
            (
                NotServing::CannotTell("the trust list is unreadable".to_owned()),
                "the trust list is unreadable.",
            ),
        ] {
            let dir = tempfile::tempdir().expect("a folder");
            let answers = Answers::with(locked);

            let shown = rows(
                &[not_served(kind, "acme/app", not)],
                &stores(&dir),
                &answers,
                now(),
            );

            assert_eq!(shown.len(), 1, "{shown:?}");
            let row = &shown[0];
            assert_eq!(row.state, LockShownState::NotRead, "{kind:?}");
            let why = row.why.as_deref().expect("why");
            assert!(why.contains(says), "{kind:?}: {why}");
            assert!(why.contains("does not read its lock"), "{why}");
            assert_eq!(row.who_acts, None);
            assert_eq!(row.read_at, None);
            assert!(row.residuals.is_empty());
            assert!(
                answers.asked().is_empty(),
                "a repo no account serves is never read"
            );
        }
    }
}

#[test]
fn a_repo_served_on_one_clone_and_not_another_has_the_served_row_alone() {
    let dir = tempfile::tempdir().expect("a folder");
    let answers = Answers::with(locked);
    let repo = served(Kind::GitHub, "acme/app");

    let shown = rows(
        &[
            not_served(Kind::GitHub, "acme/app", NotServing::NotAdmitted),
            repo,
        ],
        &stores(&dir),
        &answers,
        now(),
    );

    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0].state, LockShownState::Locked);
    assert_eq!(answers.asked(), ["acme/app"]);
}

#[test]
fn a_repo_purlis_cannot_name_has_a_row_that_says_so() {
    let odd = served(Kind::GitHub, "no-owner");
    assert!(
        place_of(&odd).is_err(),
        "the stand-in is a path no place takes"
    );
    let dir = tempfile::tempdir().expect("a folder");
    let answers = Answers::with(locked);

    let shown = rows(&[odd.clone(), odd], &stores(&dir), &answers, now());

    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0].state, LockShownState::NotRead);
    let why = shown[0].why.as_deref().expect("why");
    assert!(
        why.starts_with("purlis cannot name this repo, so it does not read its lock: "),
        "{why}"
    );
    assert!(answers.asked().is_empty());
}

#[test]
fn an_acceptance_kept_for_another_repo_at_the_same_path_is_not_this_repos() {
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let repo = served(Kind::GitHub, "acme/app");
    seed_accepted(
        &stores,
        &place_of(&repo).expect("a place"),
        REPO_ID + 1,
        &[Gap::TagsNotLocked],
    );

    let row = rows(&[repo], &stores, &Answers::with(tags_open), now()).remove(0);

    assert_eq!(row.state, LockShownState::NotLocked);
    assert!(row.gaps.iter().all(|gap| !gap.accepted), "{row:?}");
}

#[test]
fn a_repo_with_an_open_gap_and_the_persons_bypass_says_the_person_can_bypass() {
    let row = one_row(Kind::GitHub, |one| {
        let person = Bypass {
            actor: Actor::User(named(PERSON_ID, PERSON)),
            mode: BypassMode::Always,
        };
        let mut protection = protected(vec![person], Some(true));
        protection
            .rulesets
            .retain(|one| one.target == Target::Branch);
        facts_of(one, Ok(protection))
    });

    assert_eq!(row.state, LockShownState::NotLocked);
    assert!(row.person_can_bypass, "{row:?}");
    let open = one_row(Kind::GitHub, tags_open);
    assert!(!open.person_can_bypass, "{open:?}");
}

fn rule_named(name: &str, id: u64) -> RulesetRef {
    RulesetRef {
        id: RulesetId::Id(id),
        level: Level::Repository,
        target: Target::Branch,
        name: name.to_owned(),
    }
}

fn covers() -> Covers {
    Covers {
        include: vec!["~DEFAULT_BRANCH".to_owned()],
        exclude: vec![],
        default_branch: Some("main".to_owned()),
    }
}

/// The words of a bypass by `actor` on `kind`, as its reader names it.
fn bypass_said(kind: Kind, actor: Actor) -> String {
    let ruleset = match kind {
        Kind::GitHub => rule_named("guard", 101),
        Kind::GitLab => rule_named("protected branch main", 7),
    };
    gap_words(
        kind,
        &Gap::OtherBypassActor {
            ruleset,
            covers: covers(),
            actor,
            mode: BypassMode::Always,
        },
    )
}

fn named(id: u64, name: &str) -> Named {
    Named {
        id,
        name: name.to_owned(),
    }
}

#[test]
fn each_actor_on_github_is_said_once_with_its_noun() {
    let said = |actor| bypass_said(Kind::GitHub, actor);
    for (actor, words) in [
        (
            Actor::User(named(42, "user 42")),
            "The user with id 42 can bypass the ruleset guard at any time.",
        ),
        (
            Actor::User(named(43, "a-login")),
            "A-login can bypass the ruleset guard at any time.",
        ),
        (
            Actor::Team(named(7, "team 7")),
            "The team with id 7 can bypass the ruleset guard at any time.",
        ),
        (
            Actor::Team(named(7, "release-crew")),
            "The team release-crew can bypass the ruleset guard at any time.",
        ),
        (
            Actor::Integration(named(15368, "app 15368")),
            "The app with id 15368 can bypass the ruleset guard at any time.",
        ),
        (
            Actor::Integration(named(15368, "a-bot")),
            "The app a-bot can bypass the ruleset guard at any time.",
        ),
        (
            Actor::EveryDeployKey(vec![3, 5]),
            "Every write deploy key of this repo (2 today) can bypass the ruleset guard at any \
             time. A new write deploy key reopens this.",
        ),
        (
            Actor::EveryDeployKey(vec![]),
            "Every write deploy key of this repo (none today) can bypass the ruleset guard at \
             any time. A new write deploy key reopens this.",
        ),
        (
            Actor::OrganizationAdmin,
            "An organization admin can bypass the ruleset guard at any time.",
        ),
        (
            Actor::RepositoryRole("role 5".to_owned()),
            "Everyone with the repository role with id 5 can bypass the ruleset guard at any \
             time.",
        ),
        (
            Actor::RepositoryRole("admin".to_owned()),
            "Everyone with the admin role can bypass the ruleset guard at any time.",
        ),
    ] {
        assert_eq!(said(actor), words);
    }
}

#[test]
fn each_actor_on_gitlab_is_said_once_with_its_noun_and_the_rule_by_its_name_alone() {
    let said = |actor| bypass_said(Kind::GitLab, actor);
    for (actor, words) in [
        (
            Actor::User(named(42, "user 42")),
            "The user with id 42 can bypass the protected branch main at any time.",
        ),
        (
            Actor::Team(named(9, "group 9")),
            "The group with id 9 can bypass the protected branch main at any time.",
        ),
        (
            Actor::Team(named(9, "Release crew")),
            "The group Release crew can bypass the protected branch main at any time.",
        ),
        (
            Actor::DeployKey(3),
            "The deploy key with id 3 can bypass the protected branch main at any time.",
        ),
        (
            Actor::RepositoryRole("developer".to_owned()),
            "Everyone with at least the Developer role can bypass the protected branch main at \
             any time.",
        ),
        (
            Actor::RepositoryRole("maintainer".to_owned()),
            "Everyone with at least the Maintainer role can bypass the protected branch main at \
             any time.",
        ),
    ] {
        assert_eq!(said(actor), words);
    }
}

#[test]
fn a_rule_is_named_once_on_each_forge() {
    let excluded = |kind, name: &str| {
        gap_words(
            kind,
            &Gap::ExcludedRef {
                ruleset: rule_named(name, 1),
                pattern: "release/*".to_owned(),
                uncovered: ProtectedRef::Branch("release/1".to_owned()),
            },
        )
    };
    assert_eq!(
        excluded(Kind::GitHub, "guard"),
        "The ruleset guard leaves out the branch release/1 (release/*)."
    );
    assert_eq!(
        excluded(Kind::GitLab, "protected branch main"),
        "The protected branch main leaves out the branch release/1 (release/*)."
    );
    let off = gap_words(
        Kind::GitHub,
        &Gap::NotEnforced {
            ruleset: rule_named("guard", 1),
            enforcement: Enforcement::Evaluate,
            uncovered: ProtectedRef::Tags,
        },
    );
    assert_eq!(
        off,
        "The ruleset guard is set to evaluate only, so every tag is not protected."
    );
}

#[test]
fn a_classic_protection_bypass_names_the_list_it_is_on() {
    let said = |list, actor| {
        gap_words(
            Kind::GitHub,
            &Gap::ClassicProtectionBypass {
                branch: "main".to_owned(),
                list,
                actor,
            },
        )
    };
    assert_eq!(
        said(
            ClassicList::PullRequestAllowance,
            Actor::Team(named(7, "release-crew"))
        ),
        "The team release-crew can bypass the branch protection of main, as one allowed to skip \
         its required pull requests."
    );
    assert_eq!(
        said(
            ClassicList::PushRestriction,
            Actor::User(named(43, "a-login"))
        ),
        "A-login can bypass the branch protection of main, as one allowed to push to it."
    );
    assert_eq!(
        said(
            ClassicList::AdminsNotEnforced,
            Actor::RepositoryRole("admin".to_owned())
        ),
        "Everyone with the admin role can bypass the branch protection of main, as an admin, \
         since it is not enforced for admins."
    );
}

#[test]
fn an_accepted_gap_is_shown_by_the_names_the_forge_gives_now() {
    let crew = |name: &str| Bypass {
        actor: Actor::Team(named(7, name)),
        mode: BypassMode::Always,
    };
    let renamed =
        move |one: &Served| facts_of(one, Ok(protected(vec![crew("release-crew")], Some(false))));
    let dir = tempfile::tempdir().expect("a folder");
    let stores = stores(&dir);
    let repo = served(Kind::GitHub, "acme/app");
    // Accepted while the team and the rulesets had other names: the same gaps by identity.
    let mut before = protected(vec![crew("old-crew")], Some(false));
    for ruleset in &mut before.rulesets {
        ruleset.name = format!("old-{}", ruleset.name);
    }
    let then = lock::read(&facts_of(&repo, Ok(before)), &[]);
    let LockState::NotLocked { open, .. } = then.state else {
        panic!("{then:?}");
    };
    seed_accepted(&stores, &place_of(&repo).expect("a place"), REPO_ID, &open);

    let row = rows(&[repo], &stores, &Answers::with(renamed), now()).remove(0);

    assert_eq!(row.state, LockShownState::LockedExcept, "{row:?}");
    let said: Vec<&str> = row.gaps.iter().map(|gap| gap.says.as_str()).collect();
    assert_eq!(
        said,
        [
            "The team release-crew can bypass the ruleset branches at any time.",
            "The team release-crew can bypass the ruleset tags at any time.",
        ],
    );
}

/// **One lock read per repo when chats start at once** (#9507): after a restart, N chats on one
/// repo each look at its lock on a thread of their own, and a stale cache is read from the forge
/// once; the others wait for that read and answer with it.
#[test]
fn chats_looking_at_once_read_a_stale_repos_lock_once() {
    const CHATS: usize = 8;
    let dir = tempfile::tempdir().expect("a folder");
    let answers = Answers::with(|one| {
        std::thread::sleep(Duration::from_millis(200));
        locked(one)
    });
    let at_once = std::sync::Barrier::new(CHATS);
    let rows: Vec<LockRow> = std::thread::scope(|scope| {
        let looking: Vec<_> = (0..CHATS)
            .map(|_| {
                scope.spawn(|| {
                    let stores = stores(&dir);
                    at_once.wait();
                    rows(
                        &[served(Kind::GitHub, "acme/app")],
                        &stores,
                        &answers,
                        now(),
                    )
                    .remove(0)
                })
            })
            .collect();
        looking
            .into_iter()
            .map(|one| one.join().expect("looked"))
            .collect()
    });
    assert_eq!(answers.asked(), ["acme/app"], "the forge was read once");
    assert!(rows.iter().all(|row| row == &rows[0]), "{rows:?}");
    assert_eq!(rows[0].state, LockShownState::Locked);
}

/// One repo's read in flight holds back no other repo's.
#[test]
fn a_read_in_flight_holds_back_no_other_repo() {
    let dir = tempfile::tempdir().expect("a folder");
    let (started, wait) = std::sync::mpsc::channel::<()>();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let released = Mutex::new(released);
    let started = Mutex::new(started);
    let answers = Answers::with(move |one| {
        if one.path == "acme/slow" {
            lock_held(&started).send(()).expect("told");
            lock_held(&released).recv().expect("released");
        }
        locked(one)
    });
    std::thread::scope(|scope| {
        let slow = scope.spawn(|| {
            rows(
                &[served(Kind::GitHub, "acme/slow")],
                &stores(&dir),
                &answers,
                now(),
            )
        });
        wait.recv().expect("the slow read started");
        let other = rows(
            &[served(Kind::GitHub, "acme/app")],
            &stores(&dir),
            &answers,
            now(),
        );
        assert_eq!(other[0].state, LockShownState::Locked);
        release.send(()).expect("released");
        slow.join().expect("read");
    });
}

/// **A look that waited answers with the read it waited for, however its clock reads**
/// (#9507): a chat whose `now` was taken a moment before the reading chat's finds that read
/// later than its own `now`, and still answers with it instead of reading the forge again.
#[test]
fn a_look_that_waited_answers_with_a_read_made_after_its_own_now() {
    let dir = tempfile::tempdir().expect("a folder");
    let (started, wait) = std::sync::mpsc::channel::<()>();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let started = Mutex::new(Some(started));
    let released = Mutex::new(released);
    let answers = Answers::with(move |one| {
        if let Some(started) = lock_held(&started).take() {
            started.send(()).expect("told");
            lock_held(&released).recv().expect("released");
        }
        locked(one)
    });
    let later: Timestamp = "2026-12-10T12:00:01Z".parse().expect("a time");
    let rows: Vec<LockRow> = std::thread::scope(|scope| {
        let reading = scope.spawn(|| {
            rows(
                &[served(Kind::GitHub, "acme/app")],
                &stores(&dir),
                &answers,
                later,
            )
            .remove(0)
        });
        wait.recv().expect("the read started");
        let waiting = scope.spawn(|| {
            rows(
                &[served(Kind::GitHub, "acme/app")],
                &stores(&dir),
                &answers,
                now(),
            )
            .remove(0)
        });
        // Let the waiting look reach the read in flight before it ends.
        std::thread::sleep(Duration::from_millis(300));
        release.send(()).expect("released");
        [reading, waiting]
            .into_iter()
            .map(|one| one.join().expect("looked"))
            .collect()
    });
    assert_eq!(answers.asked(), ["acme/app"], "the forge was read once");
    assert_eq!(rows[0], rows[1]);
}

/// **GitLab's CI route in words** (#7214): a variable by its key and, where it has one, its
/// environment; a runner by its description, or by its id where it has none.
#[test]
fn gitlabs_ci_route_gaps_are_said_by_key_and_by_runner() {
    use purlis_core::forge::lock::CiVariable;
    let variable = |key: &str, scope: &str| Gap::CiVariableUnprotected {
        variable: CiVariable {
            key: key.to_owned(),
            environment_scope: scope.to_owned(),
        },
    };
    for (gap, words) in [
        (
            variable("NPM_TOKEN", "*"),
            "The CI/CD variable NPM_TOKEN is not protected, so a pipeline on a branch a chat \
             pushes can read it.",
        ),
        (
            variable("PROD_DB_URL", "production"),
            "The CI/CD variable PROD_DB_URL (environment production) is not protected, so a \
             pipeline on a branch a chat pushes can read it.",
        ),
        (
            Gap::CiRunnerUnprotected {
                runner: named(11, "build-box"),
            },
            "The runner build-box takes jobs from any branch, so a pipeline on a branch a chat \
             pushes runs on it.",
        ),
        (
            Gap::CiRunnerUnread {
                runner: named(12, "runner 12"),
            },
            "purlis cannot see whether the runner with id 12 takes jobs from any branch.",
        ),
        (
            Gap::CiJobTokenPushes,
            "A CI/CD job's token may push to this repo, so a pipeline on a branch a chat pushes \
             can push as you, past purlis's branch rules.",
        ),
        (
            Gap::CiGroupVariablesUnread {
                group: named(7, "acme"),
            },
            "purlis cannot see whether the group acme, or a group above it, hands this \
             project's pipelines a CI/CD variable that is not protected.",
        ),
        (
            Gap::GroupBranchRulesUnread {
                group: named(7, "acme"),
            },
            "purlis cannot see whether the group acme, or a group above it, has a protected \
             branch rule that lets someone else push to this project's branches.",
        ),
        (
            Gap::NestedTagsUnconfirmed,
            "purlis cannot confirm that the protected tag rule * also covers a tag with a / in \
             its name, such as release/v1, so a chat may be able to make one.",
        ),
        (
            Gap::CiProtectedBranchPattern {
                rule: purlis_core::forge::lock::ProtectedPattern {
                    id: 2,
                    pattern: "release/*".to_owned(),
                },
            },
            "The protected branch rule release/* can match a branch a chat makes. That branch \
             is then protected, so its pipelines, a merge request's included, get the protected \
             CI/CD variables and runners.",
        ),
    ] {
        assert_eq!(gap_words(Kind::GitLab, &gap), words);
    }
}

/// A free-tier project whose rules name roles only says so, and the CI route's residuals are
/// said beside the others.
#[test]
fn a_gitlab_project_whose_rules_name_roles_only_says_so_with_the_ci_residuals() {
    let row = one_row(Kind::GitLab, |one| {
        facts_of(
            one,
            Ok(Protection {
                roles_only: true,
                unread_group_rules: None,
                nested_tags_unconfirmed: false,
                ci: Some(purlis_core::forge::lock::CiRoute {
                    on: true,
                    job_token_pushes: false,
                    unprotected_variables: vec![],
                    runners: vec![],
                    group: None,
                    protected_patterns: vec![],
                }),
                ..protected(vec![], Some(false))
            }),
        )
    });

    for words in [
        "name roles only, so every Maintainer gets past them",
        "a job token that acts as you",
        "Only turning CI/CD off closes it, and only turning off its push narrows it",
        "A tag it makes under a protected tag rule you may create under is protected",
        "the CI/CD variables the instance hands down",
    ] {
        assert!(
            row.residuals.iter().any(|one| one.contains(words)),
            "{words}: {:?}",
            row.residuals
        );
    }
    assert_eq!(row.residuals.len(), lock::RESIDUALS.len() + 3);
}

#[test]
fn a_gitlab_sign_in_refused_the_ci_variables_cannot_read_and_says_only_a_maintainer_may() {
    let why = cannot_read_words(
        Kind::GitLab,
        "reading the CI/CD variables of acme/app: 403 Forbidden",
    );
    assert!(
        why.starts_with("GitLab shows a project's CI/CD variables only to a Maintainer"),
        "{why}"
    );
}
