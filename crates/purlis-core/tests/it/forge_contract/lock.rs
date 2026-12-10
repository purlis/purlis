// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's reads into the lock facts** (G6a, #7207, ADR 0128): one row per gap kind the lock
//! names (`src/forge/lock.rs`), each GitHub's recorded answers read into [`Facts`] by
//! [`Forge::lock_facts_over`] and then into a [`Lock`], over the recorded transport and over the
//! native one. A read the sign-in may not make, or an answer in words purlis does not know,
//! reads as cannot read, never as locked.
//!
//! The recordings are `tests/forge_contract/github/lock.<scene>.json`, each listed in [`SCENES`].
//! `user` and the repo are recorded from github.com (purlis/purlis, trimmed, the sign-in's login
//! and id replaced by a stand-in); the rulesets and branch protection are hand-written from
//! GitHub's documented shape, as each recording's `source` says, because a chat's forge route
//! refuses those reads.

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
    "update_only",
    "no_update",
    "tags_without_creation",
    "disabled",
    "unknown_enforcement",
    "unknown_target",
    "unknown_level",
    "unknown_mode",
    "detail_refused",
    "page_cap",
    "admin_not_enforced",
    "restrictions",
    "allowance_list_missing",
    "organization_empty",
    "admin_empty_list",
];

const REPO: &str = "purlis/purlis";

/// The login the recordings' `user` answers.
const PERSON: &str = "octo-person";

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

/// GitHub shows a repository ruleset's bypass list only to who can edit it, and a branch's
/// classic protection only to an admin of the repo: a sign-in that is neither reads neither.
#[test]
fn a_github_sign_in_that_cannot_edit_the_rulesets_cannot_read_the_lock() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "bypass_hidden",
            how,
            &["branch protection of main", "Not Found"],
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

/// The strict reading of "restricts" (`docs/research/forge-credential-lock.md`, section 8): a
/// ruleset that restricts updates but not deletions locks nothing.
#[test]
fn a_github_branch_ruleset_that_restricts_only_updates_leaves_the_default_branch_not_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("update_only", how, &[]).state,
            open(vec![Gap::DefaultBranchNotLocked {
                branch: "main".to_owned()
            }])
        );
    }
}

#[test]
fn a_github_branch_ruleset_that_does_not_restrict_updates_leaves_the_default_branch_not_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("no_update", how, &[]).state,
            open(vec![Gap::DefaultBranchNotLocked {
                branch: "main".to_owned()
            }])
        );
    }
}

/// A tag can be made where none was, so a tag ruleset must restrict creations too.
#[test]
fn a_github_tag_ruleset_that_does_not_restrict_creations_reads_tags_not_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("tags_without_creation", how, &[]).state,
            open(vec![Gap::TagsNotLocked])
        );
    }
}

#[test]
fn a_disabled_github_ruleset_reads_not_enforced() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("disabled", how, &[]).state,
            open(vec![Gap::NotEnforced {
                ruleset: "purlis: branches".to_owned(),
                enforcement: Enforcement::Disabled,
                uncovered: main_branch(),
            }])
        );
    }
}

#[test]
fn a_github_enforcement_purlis_does_not_know_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "unknown_enforcement",
            how,
            &["ruleset 101", "an enforcement purlis does not know: paused"],
        );
    }
}

#[test]
fn a_github_ruleset_target_purlis_does_not_know_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "unknown_target",
            how,
            &["ruleset 101", "a target purlis does not know: environment"],
        );
    }
}

#[test]
fn a_github_ruleset_level_purlis_does_not_know_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "unknown_level",
            how,
            &["ruleset 101", "a level purlis does not know: Galaxy"],
        );
    }
}

#[test]
fn a_github_bypass_mode_purlis_does_not_know_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "unknown_mode",
            how,
            &["ruleset 102", "a bypass mode purlis does not know: audit"],
        );
    }
}

/// A ruleset listed whose detail cannot be read is not a ruleset missing: the read fails.
#[test]
fn a_github_ruleset_whose_detail_read_fails_after_the_list_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "detail_refused",
            how,
            &["ruleset 101 of purlis/purlis", "Resource not accessible"],
        );
    }
}

/// A list that fills every page read may go on past it: unreadable, never cut short.
#[test]
fn a_github_ruleset_list_that_fills_every_page_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "page_cap",
            how,
            &["rulesets of purlis/purlis", "more than 300 rulesets"],
        );
    }
}

/// Classic protection not enforced for admins lets every admin past it, the person among them.
#[test]
fn githubs_classic_protection_not_enforced_for_admins_names_the_admin_person_and_the_admin_role() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("admin_not_enforced", how, &[]).state,
            LockState::NotLocked {
                open: vec![Gap::ClassicProtectionBypass {
                    branch: "main".to_owned(),
                    actor: Actor::RepositoryRole("admin".to_owned()),
                }],
                accepted: vec![Gap::PersonCanBypass],
            }
        );
    }
}

#[test]
fn githubs_classic_push_restrictions_that_allow_another_user_read_a_classic_bypass() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("restrictions", how, &[]).state,
            open(vec![Gap::ClassicProtectionBypass {
                branch: "main".to_owned(),
                actor: Actor::User("octo-other".to_owned()),
            }])
        );
    }
}

/// Bypass allowances that name no list of some kind are not an empty list: they cannot be read.
#[test]
fn githubs_classic_bypass_allowances_missing_a_list_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "allowance_list_missing",
            how,
            &["branch protection of main", "no list of apps"],
        );
    }
}

/// An organization ruleset's bypass list shows only to who can edit it, which the repo's answer
/// cannot tell: an empty one reads as not shown.
#[test]
fn a_github_organization_ruleset_with_an_empty_bypass_list_reads_unread() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("organization_empty", how, &[]).state,
            open(vec![Gap::OrganizationRulesetUnread {
                ruleset: "purlis org: branches".to_owned()
            }])
        );
    }
}

/// B2: GitHub may answer a sign-in that cannot edit a repository ruleset an empty bypass list,
/// so a non-admin's empty list is not shown, never "nobody bypasses". With main's classic
/// protection answered `Branch not protected`, nothing but that rule keeps it from reading
/// locked.
#[test]
fn a_non_admins_empty_repository_bypass_list_never_reads_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "admin_empty_list",
            how,
            &["bypass list of ruleset purlis: branches", "not shown"],
        );
    }
}
