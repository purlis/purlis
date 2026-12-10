// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's reads into the lock facts** (G6a, #7207, ADR 0128): one row per gap kind the lock
//! names (`src/forge/lock.rs`), each GitHub's recorded answers read into [`Facts`] by
//! [`Forge::lock_facts_over`] and then into a [`Lock`], over the recorded transport and over the
//! native one. A read the sign-in may not make, or an answer in words purlis does not know,
//! reads as cannot read, never as locked.
//!
//! The recordings are `tests/forge_contract/github/lock.<scene>.json`, each listed in [`SCENES`].
//! `user` and the repo are recorded from github.com (purlis/purlis, trimmed); the rulesets and
//! branch protection are hand-written from GitHub's documented shape, as each recording's
//! `source` says, because a chat's forge route refuses those reads.

use super::*;
use purlis_core::forge::lock::{
    self, Actor, BypassMode, Enforcement, Facts, Gap, Lock, LockState, ProtectedRef,
};

/// Every lock scene recorded under `tests/forge_contract/github/`, as `lock.<scene>.json`.
pub(crate) const SCENES: &[&str] = &[
    "locked",
    "person",
    "role",
    "not_enforced",
    "excluded",
    "other_actor",
    "exempt",
    "default_branch",
    "publishing",
    "tags",
    "classic",
    "organization",
    "bypass_hidden",
    "unknown_actor",
    "classic_not_found",
    "rulesets_refused",
];

const REPO: &str = "purlis/purlis";

/// The login the recordings' `user` answers.
const PERSON: &str = "diazoxide";

const HOWS: [How; 2] = [How::Recorded, How::Native];

/// GitHub's facts for `scene`, read as `how` says, with `publishing` as the publishing branches;
/// every recorded exchange was asked for.
fn facts(scene: &str, how: How, publishing: &[&str]) -> Facts {
    let text = recording("github", &format!("lock.{scene}"));
    let publishing: Vec<String> = publishing.iter().map(|b| (*b).to_owned()).collect();
    let forge = Forge::default_of(Kind::GitHub);
    match how {
        How::Recorded => {
            let recorded = Arc::new(Recorded::parse(&text).unwrap());
            let facts = forge.lock_facts_over(recorded.clone(), &caller(), REPO, &publishing);
            spent(&recorded);
            facts
        }
        _ => {
            let (transports, me, check) = native::served("github", default_host("github"), &text);
            let facts = forge.lock_facts_for(transports, &me, REPO, &publishing);
            check();
            facts
        }
    }
}

/// The lock of `scene`, with no gap accepted, after checking it names the person as who acts.
fn lock_of(scene: &str, how: How, publishing: &[&str]) -> Lock {
    let lock = lock::read(&facts(scene, how, publishing), &[]);
    assert_eq!(lock.repo, REPO);
    assert_eq!(lock.who_acts.login, PERSON, "{scene}: who acts");
    lock
}

fn open(gaps: Vec<Gap>) -> LockState {
    LockState::NotLocked {
        open: gaps,
        accepted: Vec::new(),
    }
}

fn main_branch() -> ProtectedRef {
    ProtectedRef::Branch("main".to_owned())
}

#[test]
fn every_lock_scene_is_listed_once_and_its_recording_is_on_disk() {
    purlis_core::unsteered!();
    let mut seen = std::collections::HashSet::new();
    for scene in SCENES {
        assert!(seen.insert(scene), "lock.{scene} is listed twice");
        let file = recordings()
            .join("github")
            .join(format!("lock.{scene}.json"));
        assert!(file.is_file(), "no recording for lock.{scene}");
    }
}

#[test]
fn githubs_active_rulesets_with_no_bypass_on_the_default_branch_and_every_tag_read_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(lock_of("locked", how, &[]).state, LockState::Locked);
    }
}

/// The issue's acceptance: the person alone, by `pull_request` on branches and `always` on tags,
/// reads locked, with the person's bypass named.
#[test]
fn the_person_alone_bypassing_on_github_reads_locked_with_the_bypass_named() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("person", how, &[]).state,
            LockState::LockedExcept {
                accepted: vec![Gap::PersonCanBypass]
            }
        );
    }
}

/// A bypass list that names only a role, while GitHub's own `current_user_can_bypass` says the
/// sign-in can bypass: both are named.
#[test]
fn githubs_own_answer_that_the_sign_in_can_bypass_is_named_beside_the_role_it_lists() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("role", how, &[]).state,
            LockState::NotLocked {
                open: vec![Gap::OtherBypassActor {
                    ruleset: "purlis: branches".to_owned(),
                    actor: Actor::RepositoryRole("role 5".to_owned()),
                    mode: BypassMode::Always,
                }],
                accepted: vec![Gap::PersonCanBypass],
            }
        );
    }
}

#[test]
fn a_github_ruleset_in_evaluate_mode_reads_not_enforced() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("not_enforced", how, &[]).state,
            open(vec![Gap::NotEnforced {
                ruleset: "purlis: branches".to_owned(),
                enforcement: Enforcement::Evaluate,
                uncovered: main_branch(),
            }])
        );
    }
}

#[test]
fn a_github_ruleset_that_excludes_the_default_branch_reads_the_excluded_ref() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("excluded", how, &[]).state,
            open(vec![Gap::ExcludedRef {
                ruleset: "purlis: branches".to_owned(),
                pattern: "refs/heads/main".to_owned(),
                uncovered: main_branch(),
            }])
        );
    }
}

#[test]
fn an_app_on_a_github_bypass_list_reads_another_bypass_actor() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("other_actor", how, &[]).state,
            open(vec![Gap::OtherBypassActor {
                ruleset: "purlis: branches".to_owned(),
                actor: Actor::Integration("app 15368".to_owned()),
                mode: BypassMode::Always,
            }])
        );
    }
}

#[test]
fn a_team_exempt_from_a_github_ruleset_reads_an_exempt_bypass() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("exempt", how, &[]).state,
            open(vec![Gap::ExemptBypass {
                ruleset: "purlis: tags".to_owned(),
                actor: Actor::Team("team 7".to_owned()),
            }])
        );
    }
}

#[test]
fn a_github_repo_with_no_branch_ruleset_reads_its_default_branch_not_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("default_branch", how, &[]).state,
            open(vec![Gap::DefaultBranchNotLocked {
                branch: "main".to_owned()
            }])
        );
    }
}

/// The publishing branch's classic protection is read too.
#[test]
fn a_publishing_branch_outside_every_github_ruleset_reads_outside() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("publishing", how, &["gh-pages"]).state,
            open(vec![Gap::PublishingBranchOutside {
                branch: "gh-pages".to_owned()
            }])
        );
    }
}

#[test]
fn a_github_tag_ruleset_on_some_tags_reads_tags_not_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("tags", how, &[]).state,
            open(vec![Gap::TagsNotLocked])
        );
    }
}

#[test]
fn githubs_classic_protection_that_lets_another_user_bypass_reads_a_classic_bypass() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("classic", how, &[]).state,
            open(vec![Gap::ClassicProtectionBypass {
                branch: "main".to_owned(),
                actor: Actor::User("octocat".to_owned()),
            }])
        );
    }
}

#[test]
fn a_github_organization_ruleset_shown_without_its_bypass_list_reads_unread() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("organization", how, &[]).state,
            open(vec![Gap::OrganizationRulesetUnread {
                ruleset: "purlis org: branches".to_owned()
            }])
        );
    }
}

/// The cannot-read rows: each says why, and none reads locked.
fn cannot_read(scene: &str, how: How, says: &[&str]) {
    let state = lock_of(scene, how, &[]).state;
    let LockState::CannotRead(why) = &state else {
        panic!("{scene}: {state:?} is not cannot read");
    };
    for words in says {
        assert!(
            why.contains(words),
            "{scene}: {why:?} does not say {words:?}"
        );
    }
}

/// GitHub shows a repository ruleset's bypass list only to who can edit it.
#[test]
fn a_github_repository_ruleset_shown_without_its_bypass_list_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "bypass_hidden",
            how,
            &["purlis: branches", "was not shown to diazoxide"],
        );
    }
}

#[test]
fn a_github_bypass_actor_purlis_does_not_know_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read("unknown_actor", how, &["ruleset 101", "EnterpriseOwner"]);
    }
}

/// Q252: GitHub answers a sign-in without admin `404 Not Found` for a protected branch's
/// protection too, so only its `Branch not protected` is none.
#[test]
fn githubs_plain_404_for_classic_protection_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "classic_not_found",
            how,
            &["branch protection of main", "Not Found"],
        );
    }
}

#[test]
fn a_refused_read_of_githubs_rulesets_cannot_be_read_and_is_never_no_rules() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "rulesets_refused",
            how,
            &["rulesets of purlis/purlis", "Resource not accessible"],
        );
    }
}

/// GitLab's lock facts are G11's: until then they read as cannot read.
#[test]
fn gitlabs_lock_facts_are_not_read_yet_and_read_as_cannot_read() {
    purlis_core::unsteered!();
    let recorded = Arc::new(Recorded::parse(r#"{"source": "none", "exchanges": []}"#).unwrap());
    let facts =
        Forge::default_of(Kind::GitLab).lock_facts_over(recorded.clone(), &caller(), REPO, &[]);
    spent(&recorded);
    assert!(matches!(
        lock::read(&facts, &[]).state,
        LockState::CannotRead(_)
    ));
}
