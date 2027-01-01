// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each forge's reads into the lock facts** (G6a, #7207; G11, #7214; ADR 0128): one row per
//! gap kind the lock names (`src/forge/lock.rs`), each forge's recorded answers read into
//! [`Facts`] by [`Forge::lock_facts_over`] and then into a [`Lock`], over the recorded transport
//! and over the native one. A read the sign-in may not make, or an answer in words purlis does
//! not know, reads as cannot read, never as locked. The GitLab rows are in [`gitlab`].
//!
//! The recordings are `tests/forge_contract/<forge>/lock.<scene>.json`, each listed in
//! [`SCENES`] (GitHub's) or [`GITLAB_SCENES`].
//! `user` and the repo are recorded from github.com (purlis/purlis, trimmed, the sign-in's login
//! and id replaced by a stand-in); the rulesets and branch protection are hand-written from
//! GitHub's documented shape, as each recording's `source` says, because a chat's forge route
//! refuses those reads.

use super::*;
use purlis_core::forge::lock::{
    self, Actor, BypassMode, CiVariable, ClassicList, Covers, Enforcement, Facts, Gap, Level, Lock,
    LockState, Named, ProtectedPattern, ProtectedRef, Residual, RulesetId, RulesetRef, Target,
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
    "deploy_key",
    "deploy_key_added",
    "deploy_keys_refused",
    "deploy_key_disabled",
];

/// Every lock scene recorded under `tests/forge_contract/gitlab/`, as `lock.<scene>.json`.
pub(crate) const GITLAB_SCENES: &[&str] = &[
    "maintainers",
    "developers_merge",
    "no_one",
    "person_user",
    "other_user",
    "group",
    "deploy_key",
    "default_branch",
    "wildcard",
    "wildcard_overlap",
    "publishing",
    "tags",
    "tags_nested",
    "tags_overlap",
    "group_maintainer",
    "instance_admin",
    "owner",
    "branches_refused",
    "tags_refused",
    "unknown_level",
    "unknown_entry",
    "list_missing",
    "empty_list",
    "no_permissions",
    "page_cap",
    "ci_off",
    "ci_unknown",
    "ci_protected",
    "ci_variable",
    "ci_runner",
    "ci_runner_refused",
    "ci_runner_unknown",
    "ci_variables_refused",
    "ci_job_token_push",
    "ci_job_token_unknown",
    "ci_group",
    "ci_namespace_unknown",
    "ci_protected_pattern",
    "ci_private",
    "ci_access_unknown",
    "ci_variables_second_page",
    "ci_variables_malformed",
    "ci_runners_refused",
    "ci_runner_missing",
    "ci_runner_failing",
    "ci_runner_type_unknown",
    "ci_variable_unprotected_unknown",
    "ci_pattern_other_branch",
    "ci_pattern_star",
    "ci_off_wide_rule",
    "ci_variables_page_cap",
    "ci_runners_page_cap",
    "group_rules",
    "page_said",
    "page_unsaid",
    "page_contradicts",
];

/// **The GitLab doc shape class each GitLab lock recording stands for** (#9436), as its `shape`
/// names it: what part of GitLab's documented answers the row pins, so a live probe settles a
/// class at once, not one row at a time.
const GITLAB_SHAPES: &[(&str, &str)] = &[
    (
        "access-levels",
        "protected_branches.md, protected_tags.md: who an access level entry names (a role, a \
         user, a group, a deploy key, no one), and projects.md's permissions",
    ),
    (
        "branch-exact",
        "protected_branches.md: a rule naming a branch by its name, or no rule at all",
    ),
    (
        "branch-wildcard",
        "protected_branches.md, wildcard protected branches: a `*` names a branch within one \
         `/`-separated part; one only a `*` past a `/` names reads as not covered",
    ),
    (
        "tag-some",
        "protected_tags.md: a tag rule other than `*`, which names only some tags",
    ),
    (
        "unread-or-unknown",
        "a read the sign-in is refused, or an answer in words purlis does not know: cannot read",
    ),
    (
        "paging",
        "pagination: `x-next-page` says where a list ends; a full page that does not say, or a \
         page that contradicts itself, cannot be read",
    ),
    (
        "ci-route",
        "projects.md, project_level_variables.md, runners.md: the CI route",
    ),
    (
        "group-rules",
        "a project in a group, whose protected branch rules (group protected branches, Premium) \
         and variables the lock does not read",
    ),
];

/// The lock scenes of `kind` (`github` or `gitlab`).
pub(crate) fn scenes(kind: &str) -> &'static [&'static str] {
    match kind {
        "github" => SCENES,
        _ => GITLAB_SCENES,
    }
}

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

/// A ruleset as a gap names it: by `id`, `level` and `target`, with `name` shown.
fn ruleset(id: RulesetId, level: Level, target: Target, name: &str) -> RulesetRef {
    RulesetRef {
        id,
        level,
        target,
        name: name.to_owned(),
    }
}

/// The recordings' repository ruleset 101 on the default branch.
fn branches() -> RulesetRef {
    ruleset(
        RulesetId::Id(101),
        Level::Repository,
        Target::Branch,
        "purlis: branches",
    )
}

/// The recordings' repository ruleset 102 on every tag.
fn tags() -> RulesetRef {
    ruleset(
        RulesetId::Id(102),
        Level::Repository,
        Target::Tag,
        "purlis: tags",
    )
}

/// The recordings' organization ruleset 103 on the default branch.
fn org_branches() -> RulesetRef {
    ruleset(
        RulesetId::Id(103),
        Level::Organization,
        Target::Branch,
        "purlis org: branches",
    )
}

/// The refs a ruleset of `include` covers, `~DEFAULT_BRANCH` resolved to the recordings' `main`.
fn covers(include: &[&str]) -> Covers {
    Covers {
        include: include.iter().map(|p| (*p).to_owned()).collect(),
        exclude: vec![],
        default_branch: include
            .contains(&"~DEFAULT_BRANCH")
            .then(|| "main".to_owned()),
    }
}

fn named(id: u64, name: &str) -> Named {
    Named {
        id,
        name: name.to_owned(),
    }
}

#[test]
fn every_lock_scene_is_listed_once_and_its_recording_is_on_disk() {
    purlis_core::unsteered!();
    for kind in ["github", "gitlab"] {
        let mut seen = std::collections::HashSet::new();
        for scene in scenes(kind) {
            assert!(seen.insert(scene), "{kind}: lock.{scene} is listed twice");
            let file = recordings().join(kind).join(format!("lock.{scene}.json"));
            assert!(file.is_file(), "{kind}: no recording for lock.{scene}");
        }
    }
}

/// **Every GitLab lock recording names the doc shape class it stands for** (#9436): one of
/// [`GITLAB_SHAPES`], so that what a live probe confirms or refutes is known per class.
#[test]
fn every_gitlab_lock_recording_names_the_doc_shape_class_it_stands_for() {
    purlis_core::unsteered!();
    let lock_facts = std::iter::once("lock_facts".to_owned());
    for name in GITLAB_SCENES
        .iter()
        .map(|scene| format!("lock.{scene}"))
        .chain(lock_facts)
    {
        let recording: Value = serde_json::from_str(&recording("gitlab", &name)).unwrap();
        let shape = recording["shape"].as_str();
        assert!(
            GITLAB_SHAPES.iter().any(|(class, _)| Some(*class) == shape),
            "gitlab/{name}.json names the shape {shape:?}, none of GITLAB_SHAPES"
        );
    }
}

#[test]
fn githubs_active_rulesets_with_no_bypass_on_the_default_branch_and_every_tag_read_locked() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(lock_of("locked", how, &[]).state, LockState::Locked);
    }
}

/// **GitHub's CI route is not read** (#7214): its lock says so, so a locked GitHub repo is never
/// read as one whose pipelines reach nothing; GitLab's, which is read, does not.
#[test]
fn a_github_lock_says_its_ci_route_is_not_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert!(
            lock_of("locked", how, &[])
                .residuals()
                .contains(&Residual::CiRouteUnread)
        );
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
                    ruleset: branches(),
                    covers: covers(&["~DEFAULT_BRANCH"]),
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
                ruleset: branches(),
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
                ruleset: branches(),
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
                ruleset: branches(),
                covers: covers(&["~DEFAULT_BRANCH"]),
                actor: Actor::Integration(named(15368, "app 15368")),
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
                ruleset: tags(),
                covers: covers(&["refs/tags/**/*"]),
                actor: Actor::Team(named(7, "team 7")),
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
                list: ClassicList::PullRequestAllowance,
                actor: Actor::User(named(1, "octocat")),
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
                ruleset: org_branches(),
                covers: covers(&["~DEFAULT_BRANCH"]),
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
                ruleset: branches(),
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
                    list: ClassicList::AdminsNotEnforced,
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
                list: ClassicList::PushRestriction,
                actor: Actor::User(named(1000002, "octo-other")),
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
                ruleset: org_branches(),
                covers: covers(&["~DEFAULT_BRANCH"]),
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

/// #9449: GitHub's deploy key bypass names every deploy key of the repo, so it is read as the
/// ids of those that can write (3 and 5; 4 is read only).
#[test]
fn a_github_deploy_key_bypass_reads_the_ids_of_the_repos_write_keys() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("deploy_key", how, &[]).state,
            open(vec![Gap::OtherBypassActor {
                ruleset: branches(),
                covers: covers(&["~DEFAULT_BRANCH"]),
                actor: Actor::EveryDeployKey(vec![3, 5]),
                mode: BypassMode::Always,
            }])
        );
    }
}

/// #9449: a write key added after the person accepted the deploy key bypass is a way past they
/// have not seen, so the gap reads open again.
#[test]
fn a_github_write_deploy_key_added_after_an_accept_reopens_the_gap() {
    purlis_core::unsteered!();
    for how in HOWS {
        let LockState::NotLocked { open: before, .. } = lock_of("deploy_key", how, &[]).state
        else {
            panic!("the deploy key bypass is a gap");
        };
        assert!(matches!(
            lock::read(&facts("deploy_key", how, &[]), &before).state,
            LockState::LockedExcept { .. }
        ));
        assert_eq!(
            lock::read(&facts("deploy_key_added", how, &[]), &before).state,
            LockState::NotLocked {
                open: vec![Gap::OtherBypassActor {
                    ruleset: branches(),
                    covers: covers(&["~DEFAULT_BRANCH"]),
                    actor: Actor::EveryDeployKey(vec![3, 5, 6]),
                    mode: BypassMode::Always,
                }],
                accepted: vec![],
            }
        );
    }
}

/// #9449: where the deploy keys a bypass names cannot be read, neither can the lock, and the
/// reason names who can read them.
#[test]
fn a_github_deploy_key_bypass_whose_keys_are_refused_cannot_be_read() {
    purlis_core::unsteered!();
    for how in HOWS {
        cannot_read(
            "deploy_keys_refused",
            how,
            &[
                "deploy keys of purlis/purlis",
                "Resource not accessible",
                "an admin of the repo",
                "read access to its administration",
            ],
        );
    }
}

/// #9449: a deploy key entry raises a gap only on a ruleset that covers a protected ref, so the
/// keys are read only there. A disabled ruleset's entry asks for none (the recording has no
/// read of them), and the lock reads the ruleset as not enforced, not as cannot read.
#[test]
fn a_github_deploy_key_bypass_on_a_disabled_ruleset_does_not_read_the_keys() {
    purlis_core::unsteered!();
    for how in HOWS {
        assert_eq!(
            lock_of("deploy_key_disabled", how, &[]).state,
            open(vec![Gap::NotEnforced {
                ruleset: branches(),
                enforcement: Enforcement::Disabled,
                uncovered: main_branch(),
            }])
        );
    }
}

/// **GitLab's reads into the lock facts** (G11, #7214): its protected branches and tags, each a
/// ruleset whose access levels are its bypass list (`src/forge/gitlab/lock.rs` says which level
/// means what). A Maintainer may delete a protected branch or tag whatever a rule lists, so every
/// rule that covers a ref names the Maintainer role, and no GitLab project reads plain locked.
mod gitlab {
    use super::*;

    pub(super) const REPO: &str = "acme/app";
    const MAIN: &str = "protected branch main";
    const TAGS: &str = "protected tags *";

    fn facts(scene: &str, how: How, publishing: &[&str]) -> Facts {
        let text = recording("gitlab", &format!("lock.{scene}"));
        let publishing: Vec<String> = publishing.iter().map(|b| (*b).to_owned()).collect();
        let forge = Forge::default_of(Kind::GitLab);
        match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let facts = forge.lock_facts_over(recorded.clone(), &caller(), REPO, &publishing);
                spent(&recorded);
                facts
            }
            _ => {
                let (transports, me, check) =
                    native::served("gitlab", default_host("gitlab"), &text);
                let facts = forge.lock_facts_for(transports, &me, REPO, &publishing);
                check();
                facts
            }
        }
    }

    fn lock_of(scene: &str, how: How, publishing: &[&str]) -> Lock {
        let lock = lock::read(&facts(scene, how, publishing), &[]);
        assert_eq!(lock.repo, REPO);
        assert_eq!(lock.who_acts.login, PERSON, "{scene}: who acts");
        lock
    }

    /// A GitLab rule as a gap names it, and the refs it covers.
    type Rule = (RulesetRef, Covers);

    /// The rule on `main`, the default branch: protected branch rule 1.
    fn main_rule() -> Rule {
        (
            ruleset(RulesetId::Id(1), Level::Repository, Target::Branch, MAIN),
            covers(&["~DEFAULT_BRANCH"]),
        )
    }

    /// The rule on every tag, `*`, which GitLab answers no id for.
    fn tags_rule() -> Rule {
        (
            ruleset(
                RulesetId::Pattern("*".to_owned()),
                Level::Repository,
                Target::Tag,
                TAGS,
            ),
            covers(&["~ALL"]),
        )
    }

    /// `rule` lets `actor` past by `mode`.
    fn past((ruleset, covers): Rule, actor: Actor, mode: BypassMode) -> Gap {
        Gap::OtherBypassActor {
            ruleset,
            covers,
            actor,
            mode,
        }
    }

    fn role(name: &str) -> Actor {
        Actor::RepositoryRole(name.to_owned())
    }

    /// Every Maintainer past `rule`: they may delete what it protects.
    fn maintainers(rule: Rule) -> Gap {
        past(rule, role("maintainer"), BypassMode::Always)
    }

    /// `open`, with the person's own bypass accepted.
    fn with_the_person(open: Vec<Gap>) -> LockState {
        LockState::NotLocked {
            open,
            accepted: vec![Gap::PersonCanBypass],
        }
    }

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

    /// GitLab's default: Maintainers push, merge and create tags. The person is one, and so is
    /// every other Maintainer.
    #[test]
    fn gitlabs_default_protection_names_the_maintainers_and_the_person_among_them() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("maintainers", how, &[]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed
                ])
            );
        }
    }

    /// `merge_access_levels` lets its actors past by merging a request: GitHub's `pull_request`.
    #[test]
    fn developers_allowed_to_merge_on_gitlab_bypass_by_merge_request() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("developers_merge", how, &[]).state,
                with_the_person(vec![
                    past(main_rule(), role("developer"), BypassMode::PullRequest),
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    /// "No one" names no one, but a Maintainer may still delete a protected ref; the person, a
    /// Developer, is not past it.
    #[test]
    fn gitlab_rules_for_no_one_still_name_the_maintainers_who_may_delete() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("no_one", how, &[]).state,
                LockState::NotLocked {
                    open: vec![
                        maintainers(main_rule()),
                        maintainers(tags_rule()),
                        Gap::NestedTagsUnconfirmed,
                    ],
                    accepted: Vec::new(),
                }
            );
        }
    }

    /// A paid tier's rules name users, and who may unprotect: the person by its user id, and
    /// Admins by `unprotect_access_levels`.
    #[test]
    fn a_gitlab_rule_naming_the_person_and_admins_who_may_unprotect_names_both() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("person_user", how, &[]).state,
                with_the_person(vec![
                    past(main_rule(), role("admin"), BypassMode::Always),
                    maintainers(main_rule()),
                    past(tags_rule(), role("admin"), BypassMode::Always),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    #[test]
    fn another_user_allowed_to_push_on_gitlab_reads_another_bypass_actor() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("other_user", how, &[]).state,
                with_the_person(vec![
                    past(
                        main_rule(),
                        Actor::User(named(42, "user 42")),
                        BypassMode::Always
                    ),
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    #[test]
    fn a_gitlab_group_allowed_to_merge_reads_a_team_bypassing_by_merge_request() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("group", how, &[]).state,
                with_the_person(vec![
                    past(
                        main_rule(),
                        Actor::Team(named(7, "acme-reviewers")),
                        BypassMode::PullRequest
                    ),
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    #[test]
    fn a_gitlab_deploy_key_allowed_to_push_reads_a_deploy_key_bypass() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("deploy_key", how, &[]).state,
                with_the_person(vec![
                    past(main_rule(), Actor::DeployKey(9), BypassMode::Always),
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    #[test]
    fn a_gitlab_project_with_no_protected_branch_reads_its_default_branch_not_locked() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("default_branch", how, &[]).state,
                with_the_person(vec![
                    maintainers(tags_rule()),
                    Gap::DefaultBranchNotLocked {
                        branch: "main".to_owned()
                    },
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    /// `release/*` names `release/next` whichever way GitLab's `*` reads a `/`, so it covers
    /// that publishing branch.
    #[test]
    fn a_gitlab_wildcard_protects_a_publishing_branch_within_one_part() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("wildcard", how, &["release/next"]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers((
                        ruleset(
                            RulesetId::Id(2),
                            Level::Repository,
                            Target::Branch,
                            "protected branch release/*",
                        ),
                        covers(&["refs/heads/release/next"]),
                    )),
                    maintainers(tags_rule()),
                    // A branch a chat makes under `release/*` is protected too (#7214).
                    Gap::CiProtectedBranchPattern {
                        rule: ProtectedPattern {
                            id: 2,
                            pattern: "release/*".to_owned(),
                        },
                    },
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    /// **A `*` that would have to run past a `/` covers nothing** (#9436): GitLab documents
    /// that its `*` does, but no answer recorded from a GitLab shows it, so `release/*` is not
    /// read as protecting `release/v1/next`, which reads outside every rule.
    #[test]
    fn a_gitlab_wildcard_never_reads_as_protecting_a_branch_nested_below_it() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("wildcard", how, &["release/v1/next"]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::PublishingBranchOutside {
                        branch: "release/v1/next".to_owned()
                    },
                    Gap::CiProtectedBranchPattern {
                        rule: ProtectedPattern {
                            id: 2,
                            pattern: "release/*".to_owned(),
                        },
                    },
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    /// **A wider rule's Developers count on a nested branch an exact rule covers** (#10044's
    /// review, H1): `team/a/release` is held for Maintainers by its own rule, and `team/*`, which
    /// GitLab documents as naming it too, lets Developers push. GitLab grants the most permissive
    /// rule that names a branch, so with every Maintainer gap accepted the lock still reads not
    /// locked, with the Developers named: never locked on the narrow reading alone.
    #[test]
    fn a_wider_gitlab_rules_developers_keep_a_nested_branch_its_exact_rule_covers_not_locked() {
        purlis_core::unsteered!();
        let exact = (
            ruleset(
                RulesetId::Id(2),
                Level::Repository,
                Target::Branch,
                "protected branch team/a/release",
            ),
            covers(&["refs/heads/team/a/release"]),
        );
        let team = (
            ruleset(
                RulesetId::Id(3),
                Level::Repository,
                Target::Branch,
                "protected branch team/*",
            ),
            covers(&["refs/heads/team/a/release"]),
        );
        let accepted = vec![
            Gap::PersonCanBypass,
            maintainers(main_rule()),
            maintainers(exact),
            maintainers(team.clone()),
            maintainers(tags_rule()),
            Gap::NestedTagsUnconfirmed,
        ];
        for how in HOWS {
            let state = lock::read(
                &facts("wildcard_overlap", how, &["team/a/release"]),
                &accepted,
            )
            .state;
            let LockState::NotLocked { open, .. } = &state else {
                panic!("{state:?} is not not locked");
            };
            assert_eq!(
                open,
                &[past(team.clone(), role("developer"), BypassMode::Always)]
            );
        }
    }

    #[test]
    fn a_publishing_branch_no_gitlab_rule_names_reads_outside() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("publishing", how, &["pages"]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::PublishingBranchOutside {
                        branch: "pages".to_owned()
                    },
                    // `release/*` names no branch the lock covers, and a branch a chat makes
                    // under it is protected (#7214).
                    Gap::CiProtectedBranchPattern {
                        rule: ProtectedPattern {
                            id: 2,
                            pattern: "release/*".to_owned(),
                        },
                    },
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    #[test]
    fn a_gitlab_protected_tag_rule_on_some_tags_reads_tags_not_locked() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("tags", how, &[]).state,
                with_the_person(vec![maintainers(main_rule()), Gap::TagsNotLocked])
            );
        }
    }

    /// GitLab's `**/*` names only tags holding a `/` (its `*` runs past one), so `v1.0` is not
    /// protected; read with GitHub's meaning, the same text would name every tag.
    #[test]
    fn a_gitlab_tag_rule_spelled_like_githubs_every_tag_reads_tags_not_locked() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("tags_nested", how, &[]).state,
                with_the_person(vec![maintainers(main_rule()), Gap::TagsNotLocked])
            );
        }
    }

    /// **GitLab's `*` may stop at a `/`** (#10046): GitLab documents its `*` as running past
    /// one, but no answer recorded from a GitLab shows it, so a `*` tag rule covers every tag
    /// only on a reading the lock never takes on a guess. The gap names it, and the lock is not
    /// locked until the person accepts it.
    #[test]
    fn a_gitlab_star_tag_rule_names_tags_holding_a_slash_as_unconfirmed() {
        purlis_core::unsteered!();
        for how in HOWS {
            let state = lock_of("maintainers", how, &[]).state;
            let LockState::NotLocked { open, .. } = &state else {
                panic!("{state:?} is not not locked");
            };
            assert!(open.contains(&Gap::NestedTagsUnconfirmed), "{open:?}");
        }
    }

    /// **Every tag rule's creators count where `*` covers the tags** (#10046): GitLab grants a
    /// tag's creation where any rule that names it allows it, so with `*` for Maintainers and
    /// `v*` for Developers, the Developers may still create protected tags. A reading that
    /// counted only `*`'s creators named the Maintainers alone.
    #[test]
    fn overlapping_gitlab_tag_rules_count_every_rules_creators_where_star_covers_the_tags() {
        purlis_core::unsteered!();
        let v_rule = (
            ruleset(
                RulesetId::Pattern("v*".to_owned()),
                Level::Repository,
                Target::Tag,
                "protected tags v*",
            ),
            covers(&["~ALL"]),
        );
        for how in HOWS {
            let state = lock_of("tags_overlap", how, &[]).state;
            let LockState::NotLocked { open, .. } = &state else {
                panic!("{state:?} is not not locked");
            };
            for gap in [
                past(v_rule.clone(), role("developer"), BypassMode::Always),
                maintainers(tags_rule()),
                Gap::NestedTagsUnconfirmed,
            ] {
                assert!(open.contains(&gap), "{gap:?} not in {open:?}");
            }
        }
    }

    /// The sign-in's role is the higher of its project's and its group's: a Developer of the
    /// project who is a Maintainer of its group is past a rule for Maintainers.
    #[test]
    fn a_sign_in_maintaining_the_group_is_past_a_gitlab_rule_for_maintainers() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("group_maintainer", how, &[]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed
                ])
            );
        }
    }

    /// An instance administrator holds every role, whatever its project role says.
    #[test]
    fn an_instance_administrator_is_past_a_gitlab_rule_for_maintainers() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("instance_admin", how, &[]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed
                ])
            );
        }
    }

    /// An Owner (level 50, which no rule lists) holds the Maintainer role and more.
    #[test]
    fn a_project_owner_is_past_a_gitlab_rule_for_maintainers() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("owner", how, &[]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed
                ])
            );
        }
    }

    /// A list the sign-in may not read is unknown, never "nothing protected".
    #[test]
    fn gitlabs_protected_branches_refused_to_the_sign_in_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "branches_refused",
                how,
                &["protected branches of acme/app", "403 Forbidden"],
            );
        }
    }

    #[test]
    fn gitlabs_protected_tags_refused_to_the_sign_in_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "tags_refused",
                how,
                &["protected tags of acme/app", "403 Forbidden"],
            );
        }
    }

    #[test]
    fn a_gitlab_access_level_purlis_does_not_know_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "unknown_level",
                how,
                &[MAIN, "an access level purlis does not know: 35"],
            );
        }
    }

    #[test]
    fn a_gitlab_access_entry_naming_no_one_purlis_knows_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "unknown_entry",
                how,
                &[MAIN, "an entry that names no one purlis knows"],
            );
        }
    }

    #[test]
    fn a_gitlab_rule_missing_a_list_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read("list_missing", how, &[MAIN, "names no merge_access_levels"]);
        }
    }

    /// GitLab answers "no one" as an entry of its own, so an empty list is one not shown, never
    /// "nobody may".
    #[test]
    fn a_gitlab_rule_showing_an_empty_list_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "empty_list",
                how,
                &[MAIN, "shows its push_access_levels empty"],
            );
        }
    }

    /// Without the sign-in's role, a rule that names a role cannot say whether the person is
    /// past it.
    #[test]
    fn a_gitlab_project_that_names_no_permissions_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "no_permissions",
                how,
                &["reading acme/app", "what the sign-in may do"],
            );
        }
    }

    /// **A project in a group never reads as if its group's rules were read** (#9436): a group
    /// may set protected branch rules (Premium) that the project's list leaves out and that let
    /// others push. They are not read, so the group is named, with CI/CD off as well as on.
    #[test]
    fn a_gitlab_project_in_a_group_names_its_groups_branch_rules_unread() {
        purlis_core::unsteered!();
        for how in HOWS {
            let lock = lock_of("group_rules", how, &[]);
            assert_eq!(
                lock.state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers(tags_rule()),
                    Gap::GroupBranchRulesUnread {
                        group: named(7, "acme"),
                    },
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    /// **Where a list ends is GitLab's `x-next-page` to say** (#9436): a host that serves one
    /// rule a page has its second page read, and no page past the one it says is the last.
    #[test]
    fn a_gitlab_list_is_read_to_the_page_x_next_page_says_is_the_last() {
        purlis_core::unsteered!();
        for how in HOWS {
            assert_eq!(
                lock_of("page_said", how, &["nightly"]).state,
                with_the_person(vec![
                    maintainers(main_rule()),
                    maintainers((
                        ruleset(
                            RulesetId::Id(2),
                            Level::Repository,
                            Target::Branch,
                            "protected branch nightly",
                        ),
                        covers(&["refs/heads/nightly"]),
                    )),
                    maintainers(tags_rule()),
                    Gap::NestedTagsUnconfirmed,
                ])
            );
        }
    }

    /// A full page that does not say whether another follows could be a list cut short.
    #[test]
    fn a_full_gitlab_page_that_does_not_say_whether_another_follows_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "page_unsaid",
                how,
                &[
                    "protected branches of acme/app",
                    "a full page 1 without saying whether another follows",
                ],
            );
        }
    }

    #[test]
    fn a_gitlab_page_whose_x_next_page_skips_a_page_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "page_contradicts",
                how,
                &[
                    "protected branches of acme/app",
                    "the page after page 1 is \"3\"",
                ],
            );
        }
    }

    #[test]
    fn a_gitlab_protected_branch_list_that_fills_every_page_cannot_be_read() {
        purlis_core::unsteered!();
        for how in HOWS {
            cannot_read(
                "page_cap",
                how,
                &[
                    "protected branches of acme/app",
                    "more than 3 pages of rules",
                    "more than purlis reads",
                ],
            );
        }
    }

    /// **The CI route** (#7214, `docs/research/gitlab-ci-route.md`): a pipeline on a branch a
    /// chat pushes gets every variable that is not protected and runs on every runner that takes
    /// jobs from any ref. Each is a gap of the same lock, beside the rules' own.
    mod ci {
        use super::*;

        /// The gaps of GitLab's default rules, which every CI scene keeps.
        fn the_rules_gaps() -> Vec<Gap> {
            vec![maintainers(main_rule()), maintainers(tags_rule())]
        }

        fn with(more: Vec<Gap>) -> LockState {
            with_the_person(
                the_rules_gaps()
                    .into_iter()
                    .chain(more)
                    .chain([Gap::NestedTagsUnconfirmed])
                    .collect(),
            )
        }

        fn variable(key: &str, scope: &str) -> Gap {
            Gap::CiVariableUnprotected {
                variable: CiVariable {
                    key: key.to_owned(),
                    environment_scope: scope.to_owned(),
                },
            }
        }

        const CI_RESIDUALS: [Residual; 2] =
            [Residual::CiJobTokenActsAsPerson, Residual::CiInstanceUnread];

        /// The names the gaps of `state` show its runners by, in order.
        fn runner_names(state: &LockState) -> Vec<String> {
            let LockState::NotLocked { open, .. } = state else {
                panic!("{state:?} is not not locked");
            };
            open.iter()
                .filter_map(|gap| match gap {
                    Gap::CiRunnerUnprotected { runner } | Gap::CiRunnerUnread { runner } => {
                        Some(runner.name.clone())
                    }
                    _ => None,
                })
                .collect()
        }

        /// CI/CD off closes the route: nothing else of it is read, no gap and no CI residual.
        #[test]
        fn a_gitlab_project_with_ci_off_reads_no_ci_gap_and_states_no_ci_residual() {
            purlis_core::unsteered!();
            for how in HOWS {
                let lock = lock_of("ci_off", how, &[]);
                assert_eq!(lock.state, with(vec![]));
                for residual in CI_RESIDUALS {
                    assert!(!lock.residuals().contains(&residual), "{residual:?}");
                }
            }
        }

        /// Every variable protected and every runner the project's own takes protected refs only:
        /// the route adds no gap, and what no setting closes is still stated.
        #[test]
        fn gitlabs_ci_with_every_variable_and_runner_protected_adds_no_gap() {
            purlis_core::unsteered!();
            for how in HOWS {
                let lock = lock_of("ci_protected", how, &[]);
                assert_eq!(lock.state, with(vec![]));
                for residual in CI_RESIDUALS {
                    assert!(lock.residuals().contains(&residual), "{residual:?}");
                }
                assert!(!lock.residuals().contains(&Residual::CiRouteUnread));
            }
        }

        #[test]
        fn a_gitlab_variable_that_is_not_protected_reads_a_gap_by_its_key_and_scope() {
            purlis_core::unsteered!();
            for how in HOWS {
                assert_eq!(
                    lock_of("ci_variable", how, &[]).state,
                    with(vec![
                        variable("NPM_TOKEN", "*"),
                        variable("PROD_DB_URL", "production"),
                    ])
                );
            }
        }

        #[test]
        fn a_gitlab_runner_that_takes_jobs_from_any_ref_reads_a_gap() {
            purlis_core::unsteered!();
            for how in HOWS {
                let state = lock_of("ci_runner", how, &[]).state;
                assert_eq!(
                    state,
                    with(vec![Gap::CiRunnerUnprotected {
                        runner: named(11, "build-box"),
                    }])
                );
                // A gap equals another by the runner's id alone: its name is checked here.
                assert_eq!(runner_names(&state), ["build-box"]);
            }
        }

        /// A runner whose protection is not shown may take a chat's jobs: unread, never
        /// protected, and the rest of the lock is still read.
        #[test]
        fn a_gitlab_runner_whose_details_are_refused_reads_unread_never_protected() {
            purlis_core::unsteered!();
            for how in HOWS {
                let state = lock_of("ci_runner_refused", how, &[]).state;
                assert_eq!(
                    state,
                    with(vec![Gap::CiRunnerUnread {
                        runner: named(12, "runner 12"),
                    }])
                );
                // A runner with no description is named by its id.
                assert_eq!(runner_names(&state), ["runner 12"]);
            }
        }

        /// A refused variables list says its status alone, never the answer's words: an answer
        /// that holds secrets is not quoted even when it fails (the recording's words are
        /// GitLab's `403 Forbidden`).
        #[test]
        fn gitlabs_ci_variables_refused_to_the_sign_in_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_variables_refused",
                    how,
                    &["CI/CD variables of acme/app", "HTTP 403"],
                );
                let LockState::CannotRead(why) = lock_of("ci_variables_refused", how, &[]).state
                else {
                    unreachable!()
                };
                assert!(!why.contains("Forbidden"), "{why}");
            }
        }

        #[test]
        fn a_gitlab_runner_access_level_purlis_does_not_know_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_runner_unknown",
                    how,
                    &["runner 11 of acme/app", "ref_protected_and_tagged"],
                );
            }
        }

        /// **The job token's push** (row 8): on, a job on a chat's branch pushes to the
        /// repository as the person, past the proxy's ref rules.
        #[test]
        fn a_gitlab_job_token_that_may_push_reads_a_gap() {
            purlis_core::unsteered!();
            for how in HOWS {
                assert_eq!(
                    lock_of("ci_job_token_push", how, &[]).state,
                    with(vec![Gap::CiJobTokenPushes])
                );
            }
        }

        /// A project answer that does not say whether the job token may push fails closed.
        #[test]
        fn a_gitlab_project_that_does_not_say_whether_its_job_token_may_push_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_job_token_unknown",
                    how,
                    &["acme/app", "whether a job token may push", "may be too old"],
                );
            }
        }

        /// A project in a group gets the variables its groups hand down, which the lock does
        /// not read: unread, never shown as none. Its group's protected branch rules are
        /// unread too (#9436).
        #[test]
        fn a_gitlab_project_in_a_group_reads_its_groups_variables_unread() {
            purlis_core::unsteered!();
            for how in HOWS {
                let state = lock_of("ci_group", how, &[]).state;
                assert_eq!(
                    state,
                    with(vec![
                        Gap::CiGroupVariablesUnread {
                            group: named(7, "acme"),
                        },
                        Gap::GroupBranchRulesUnread {
                            group: named(7, "acme"),
                        },
                    ])
                );
                let LockState::NotLocked { open, .. } = &state else {
                    unreachable!()
                };
                assert!(
                    open.iter().any(|gap| matches!(
                        gap,
                        Gap::CiGroupVariablesUnread { group } if group.name == "acme"
                    )),
                    "{open:?}"
                );
            }
        }

        #[test]
        fn a_gitlab_namespace_kind_purlis_does_not_know_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_namespace_unknown",
                    how,
                    &[
                        "acme/app",
                        "a namespace of a kind purlis does not know: elsewhere",
                    ],
                );
            }
        }

        /// **A protected branch rule wider than the lock** (row 13, #9296): a branch a chat
        /// makes under `release/*` is protected, so its pipelines, a merge request's from it
        /// included, get the protected variables and runners. The proxy does not know the
        /// forge's patterns, so it is open.
        #[test]
        fn a_gitlab_protected_branch_rule_naming_no_branch_the_lock_covers_reads_a_gap() {
            purlis_core::unsteered!();
            for how in HOWS {
                assert_eq!(
                    lock_of("ci_protected_pattern", how, &[]).state,
                    with(vec![Gap::CiProtectedBranchPattern {
                        rule: ProtectedPattern {
                            id: 2,
                            pattern: "release/*".to_owned(),
                        },
                    }])
                );
            }
        }

        /// A rule that names another branch exactly is as wide as a wildcard: a chat that makes
        /// that branch makes it protected.
        #[test]
        fn a_gitlab_protected_branch_rule_naming_another_branch_exactly_reads_a_gap() {
            purlis_core::unsteered!();
            for how in HOWS {
                assert_eq!(
                    lock_of("ci_pattern_other_branch", how, &[]).state,
                    with(vec![Gap::CiProtectedBranchPattern {
                        rule: ProtectedPattern {
                            id: 2,
                            pattern: "develop".to_owned(),
                        },
                    }])
                );
            }
        }

        /// `*` covers the default branch, and every branch a chat makes too: it is a gap
        /// beside the rule's own.
        #[test]
        fn a_gitlab_protected_branch_rule_star_that_covers_the_default_still_reads_a_gap() {
            purlis_core::unsteered!();
            for how in HOWS {
                let state = lock_of("ci_pattern_star", how, &[]).state;
                let LockState::NotLocked { open, .. } = &state else {
                    panic!("{state:?}");
                };
                assert!(
                    open.contains(&Gap::CiProtectedBranchPattern {
                        rule: ProtectedPattern {
                            id: 2,
                            pattern: "*".to_owned(),
                        },
                    }),
                    "{open:?}"
                );
            }
        }

        /// CI/CD off: a protected branch gets no pipeline, so a rule wider than the lock opens
        /// no CI route.
        #[test]
        fn a_gitlab_rule_wider_than_the_lock_with_ci_off_reads_no_ci_gap() {
            purlis_core::unsteered!();
            for how in HOWS {
                let state = lock_of("ci_off_wide_rule", how, &[]).state;
                let LockState::NotLocked { open, .. } = &state else {
                    panic!("{state:?}");
                };
                assert!(
                    !open
                        .iter()
                        .any(|gap| matches!(gap, Gap::CiProtectedBranchPattern { .. })),
                    "{open:?}"
                );
            }
        }

        /// A variables or runners list not empty past its last page read is unreadable, never
        /// cut short.
        #[test]
        fn a_gitlab_ci_list_past_the_page_cap_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_variables_page_cap",
                    how,
                    &[
                        "CI/CD variables of acme/app",
                        "more than 3 pages of variables",
                    ],
                );
                cannot_read(
                    "ci_runners_page_cap",
                    how,
                    &["runners of acme/app", "more than 3 pages of runners"],
                );
            }
        }

        /// `private` runs pipelines (seen by members only): the route is on.
        #[test]
        fn gitlabs_ci_for_members_only_is_on() {
            purlis_core::unsteered!();
            for how in HOWS {
                let lock = lock_of("ci_private", how, &[]);
                assert_eq!(lock.state, with(vec![]));
                for residual in CI_RESIDUALS {
                    assert!(lock.residuals().contains(&residual), "{residual:?}");
                }
            }
        }

        #[test]
        fn a_gitlab_ci_access_level_purlis_does_not_know_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_access_unknown",
                    how,
                    &["acme/app", "CI/CD is sometimes, which purlis does not know"],
                );
            }
        }

        /// A list ends on an empty page, never a short one: a host that serves fewer than the
        /// 100 asked still has its second page read.
        #[test]
        fn a_gitlab_variable_on_a_second_page_after_a_short_first_is_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                assert_eq!(
                    lock_of("ci_variables_second_page", how, &[]).state,
                    with(vec![variable("LATE_TOKEN", "*")])
                );
            }
        }

        /// **A variables list that is not JSON says so without any of its text**: the answer
        /// holds values, and the words are cached and shown.
        #[test]
        fn a_malformed_gitlab_variables_list_cannot_be_read_and_shows_none_of_its_text() {
            purlis_core::unsteered!();
            for how in HOWS {
                let state = lock_of("ci_variables_malformed", how, &[]).state;
                let LockState::CannotRead(why) = &state else {
                    panic!("{state:?} is not cannot read");
                };
                assert!(why.contains("CI/CD variables of acme/app"), "{why}");
                assert!(why.contains("malformed JSON"), "{why}");
                for text in ["stand-in-secret-value", "DEPLOY_TOKEN", "variable_type"] {
                    assert!(!why.contains(text), "{why:?} shows {text:?}");
                }
            }
        }

        #[test]
        fn gitlabs_runners_refused_to_the_sign_in_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_runners_refused",
                    how,
                    &["runners of acme/app", "403 Forbidden"],
                );
            }
        }

        /// A runner whose details answer 404 is unread, by its description.
        #[test]
        fn a_gitlab_runner_whose_details_are_not_found_reads_unread() {
            purlis_core::unsteered!();
            for how in HOWS {
                let state = lock_of("ci_runner_missing", how, &[]).state;
                assert_eq!(
                    state,
                    with(vec![Gap::CiRunnerUnread {
                        runner: named(12, "acme-runner"),
                    }])
                );
                assert_eq!(runner_names(&state), ["acme-runner"]);
            }
        }

        /// A runner whose details fail on the forge's side is no answer at all.
        #[test]
        fn a_gitlab_runner_whose_details_fail_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read("ci_runner_failing", how, &["runner 12 of acme/app", "500"]);
            }
        }

        #[test]
        fn a_gitlab_runner_type_purlis_does_not_know_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_runner_type_unknown",
                    how,
                    &[
                        "runners of acme/app",
                        "a type purlis does not know: cluster_type",
                    ],
                );
            }
        }

        #[test]
        fn a_gitlab_variable_that_does_not_say_whether_it_is_protected_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read(
                    "ci_variable_unprotected_unknown",
                    how,
                    &[
                        "CI/CD variables of acme/app",
                        "whether the variable DEPLOY_TOKEN is protected",
                    ],
                );
            }
        }

        #[test]
        fn a_gitlab_project_that_does_not_say_whether_ci_is_on_cannot_be_read() {
            purlis_core::unsteered!();
            for how in HOWS {
                cannot_read("ci_unknown", how, &["acme/app", "whether CI/CD is on"]);
            }
        }
    }

    /// **A project whose rules name roles only says so** (#7214): on GitLab Free a rule names
    /// roles alone, so every Maintainer is past it and no rule can name the person alone. A rule
    /// naming a user or a group (Premium and up) is no such project.
    #[test]
    fn a_gitlab_project_whose_rules_name_roles_only_says_so() {
        purlis_core::unsteered!();
        for how in HOWS {
            for (scene, roles_only) in [
                ("maintainers", true),
                // A deploy key is no user or group: Free names one in a rule too.
                ("deploy_key", true),
                ("no_one", true),
                ("developers_merge", true),
                ("ci_off", true),
                ("person_user", false),
                ("other_user", false),
                ("group", false),
            ] {
                assert_eq!(
                    lock_of(scene, how, &[])
                        .residuals()
                        .contains(&Residual::RulesNameRolesOnly),
                    roles_only,
                    "{scene}"
                );
            }
        }
    }
}

/// **One reader** (G6b, #7207, design 7.1): on every recorded lock answer of both forges, the
/// merge ask shows for a request into a branch the lock covers what the lock says of that
/// branch. Protects where no gap leaves the branch uncovered, none where one does, and unknown,
/// in the lock's own words, where the lock cannot be read. The ask reads the same exchanges the
/// lock row reads, and no other.
#[test]
fn the_merge_ask_and_the_lock_status_agree() {
    purlis_core::unsteered!();
    let mut read = Vec::new();
    for (kind, repo, scenes) in [
        ("github", REPO, SCENES),
        ("gitlab", gitlab::REPO, GITLAB_SCENES),
    ] {
        for scene in scenes {
            let publishing = agreeing::publishing(kind, scene);
            let text = recording(kind, &format!("lock.{scene}"));
            let forge = Forge::default_of(agreeing::kind(kind));
            let recorded = Arc::new(Recorded::parse(&text).unwrap());
            let facts = forge.lock_facts_over(recorded.clone(), &caller(), repo, &publishing);
            spent(&recorded);
            let lock = lock::read(&facts, &[]);
            let base = publishing.first().cloned().unwrap_or_else(|| {
                facts
                    .read
                    .as_ref()
                    .map(|protection| protection.default_branch.clone())
                    .unwrap_or_else(|_| "main".to_owned())
            });

            let asked = agreeing::ask(kind, repo, &text, &base);

            assert_eq!(
                asked,
                agreeing::the_lock_says(&lock, &base, facts.passing),
                "{kind} lock.{scene}: the merge ask into {base} and the lock disagree ({:?})",
                lock.state
            );
            read.push(format!("{kind} {scene} {:?}", asked.seen()));
        }
    }
    // #9480: an oracle that repeats the code under test agrees with it whatever both say, so
    // each scene's state is also pinned, as read once by hand from its recording.
    let pinned: Vec<String> = agreeing::PINNED
        .iter()
        .map(|(kind, scene, seen)| format!("{kind} {scene} {seen:?}"))
        .collect();
    assert_eq!(read, pinned, "each lock scene's merge ask state, as pinned");
}

/// **The watch's read leaves the lock unread** (#9480): the lock is 4 or more calls a read, and
/// the watch reads every waiting ask each round. A read that skips it asks the forge for the
/// request alone, on both forges, and says the lock was not read, never none or covered.
#[test]
fn a_read_that_skips_the_lock_asks_the_forge_nothing_of_it() {
    purlis_core::unsteered!();
    use purlis_core::mergehold::{LOCK_NOT_READ, Ruleset, TheLock};
    for (kind, repo) in [("github", REPO), ("gitlab", gitlab::REPO)] {
        let recording = json!({
            "source": "the request's read alone, as the merge ask's tests write it",
            "exchanges": [agreeing::request(kind, repo, "main")],
        });
        let recorded = Arc::new(Recorded::parse(&recording.to_string()).unwrap());
        let backend = Forge::default_of(agreeing::kind(kind)).backend_over(recorded.clone());

        let read = purlis_core::mergehold::read_with(
            Arc::from(backend),
            repo,
            12,
            std::time::Duration::from_secs(20),
            40,
            TheLock::Skipped,
        )
        .expect("the request's head was read");

        assert_eq!(
            read.facts.ruleset,
            Ruleset::Unknown(LOCK_NOT_READ.to_owned()),
            "{kind}: no lock call was made, or it would have been refused"
        );
        assert_eq!(read.facts.gaps, "", "{kind}");
        spent(&recorded);
    }
}

/// The helpers of [`the_merge_ask_and_the_lock_status_agree`].
mod agreeing {
    use super::*;
    use purlis_core::mergehold::{Ruleset, Seen};

    /// **What the merge ask shows of each lock scene** (#9480), pinned: the base the scene's
    /// request merges into is its first publishing branch, else the default branch.
    pub(super) const PINNED: &[(&str, &str, Seen)] = &[
        ("github", "locked", Seen::Protects),
        ("github", "person", Seen::Protects),
        ("github", "role", Seen::Protects),
        ("github", "not_enforced", Seen::None),
        ("github", "excluded", Seen::None),
        ("github", "other_actor", Seen::Protects),
        ("github", "exempt", Seen::Protects),
        ("github", "default_branch", Seen::None),
        ("github", "publishing", Seen::None),
        ("github", "tags", Seen::Protects),
        ("github", "classic", Seen::Protects),
        ("github", "organization", Seen::Protects),
        ("github", "bypass_hidden", Seen::Unknown),
        ("github", "unknown_actor", Seen::Unknown),
        ("github", "classic_not_found", Seen::Unknown),
        ("github", "rulesets_refused", Seen::Unknown),
        ("github", "update_only", Seen::None),
        ("github", "no_update", Seen::None),
        ("github", "tags_without_creation", Seen::Protects),
        ("github", "disabled", Seen::None),
        ("github", "unknown_enforcement", Seen::Unknown),
        ("github", "unknown_target", Seen::Unknown),
        ("github", "unknown_level", Seen::Unknown),
        ("github", "unknown_mode", Seen::Unknown),
        ("github", "detail_refused", Seen::Unknown),
        ("github", "page_cap", Seen::Unknown),
        ("github", "admin_not_enforced", Seen::Protects),
        ("github", "restrictions", Seen::Protects),
        ("github", "allowance_list_missing", Seen::Unknown),
        ("github", "organization_empty", Seen::Protects),
        ("github", "admin_empty_list", Seen::Unknown),
        ("github", "deploy_key", Seen::Protects),
        ("github", "deploy_key_added", Seen::Protects),
        ("github", "deploy_keys_refused", Seen::Unknown),
        ("github", "deploy_key_disabled", Seen::None),
        ("gitlab", "maintainers", Seen::Protects),
        ("gitlab", "developers_merge", Seen::Protects),
        ("gitlab", "no_one", Seen::Protects),
        ("gitlab", "person_user", Seen::Protects),
        ("gitlab", "other_user", Seen::Protects),
        ("gitlab", "group", Seen::Protects),
        ("gitlab", "deploy_key", Seen::Protects),
        ("gitlab", "default_branch", Seen::None),
        // #9436: `release/*` is not read as covering `release/v1/next`.
        ("gitlab", "wildcard", Seen::None),
        // #10044 H1: `team/a/release` is covered by its exact rule.
        ("gitlab", "wildcard_overlap", Seen::Protects),
        ("gitlab", "publishing", Seen::None),
        ("gitlab", "tags", Seen::Protects),
        ("gitlab", "tags_nested", Seen::Protects),
        ("gitlab", "tags_overlap", Seen::Protects),
        ("gitlab", "group_maintainer", Seen::Protects),
        ("gitlab", "instance_admin", Seen::Protects),
        ("gitlab", "owner", Seen::Protects),
        ("gitlab", "branches_refused", Seen::Unknown),
        ("gitlab", "tags_refused", Seen::Unknown),
        ("gitlab", "unknown_level", Seen::Unknown),
        ("gitlab", "unknown_entry", Seen::Unknown),
        ("gitlab", "list_missing", Seen::Unknown),
        ("gitlab", "empty_list", Seen::Unknown),
        ("gitlab", "no_permissions", Seen::Unknown),
        ("gitlab", "page_cap", Seen::Unknown),
        ("gitlab", "ci_off", Seen::Protects),
        ("gitlab", "ci_unknown", Seen::Unknown),
        ("gitlab", "ci_protected", Seen::Protects),
        ("gitlab", "ci_variable", Seen::Protects),
        ("gitlab", "ci_runner", Seen::Protects),
        ("gitlab", "ci_runner_refused", Seen::Protects),
        ("gitlab", "ci_runner_unknown", Seen::Unknown),
        ("gitlab", "ci_variables_refused", Seen::Unknown),
        ("gitlab", "ci_job_token_push", Seen::Protects),
        ("gitlab", "ci_job_token_unknown", Seen::Unknown),
        ("gitlab", "ci_group", Seen::Protects),
        ("gitlab", "ci_namespace_unknown", Seen::Unknown),
        ("gitlab", "ci_protected_pattern", Seen::Protects),
        ("gitlab", "ci_private", Seen::Protects),
        ("gitlab", "ci_access_unknown", Seen::Unknown),
        ("gitlab", "ci_variables_second_page", Seen::Protects),
        ("gitlab", "ci_variables_malformed", Seen::Unknown),
        ("gitlab", "ci_runners_refused", Seen::Unknown),
        ("gitlab", "ci_runner_missing", Seen::Protects),
        ("gitlab", "ci_runner_failing", Seen::Unknown),
        ("gitlab", "ci_runner_type_unknown", Seen::Unknown),
        ("gitlab", "ci_variable_unprotected_unknown", Seen::Unknown),
        ("gitlab", "ci_pattern_other_branch", Seen::Protects),
        ("gitlab", "ci_pattern_star", Seen::Protects),
        ("gitlab", "ci_off_wide_rule", Seen::Protects),
        ("gitlab", "ci_variables_page_cap", Seen::Unknown),
        ("gitlab", "ci_runners_page_cap", Seen::Unknown),
        ("gitlab", "group_rules", Seen::Protects),
        ("gitlab", "page_said", Seen::Protects),
        ("gitlab", "page_unsaid", Seen::Unknown),
        ("gitlab", "page_contradicts", Seen::Unknown),
    ];

    pub(super) fn kind(kind: &str) -> Kind {
        match kind {
            "github" => Kind::GitHub,
            _ => Kind::GitLab,
        }
    }

    /// The publishing branches each scene was recorded with, as its own row reads it.
    pub(super) fn publishing(kind: &str, scene: &str) -> Vec<String> {
        let branches: &[&str] = match (kind, scene) {
            ("github", "publishing") => &["gh-pages"],
            ("gitlab", "wildcard") => &["release/v1/next"],
            ("gitlab", "wildcard_overlap") => &["team/a/release"],
            ("gitlab", "publishing") => &["pages"],
            _ => &[],
        };
        branches.iter().map(|b| (*b).to_owned()).collect()
    }

    /// What the lock says of `branch`, as the merge ask shows it: the oracle the ask is held to.
    pub(super) fn the_lock_says(lock: &Lock, branch: &str, passing: bool) -> Ruleset {
        let gaps: Vec<&Gap> = match &lock.state {
            // A read that failed on the forge's own side (#9491) may pass by itself.
            LockState::CannotRead(why) if passing => return Ruleset::NotYet(why.clone()),
            LockState::CannotRead(why) => return Ruleset::Unknown(why.clone()),
            LockState::Locked => Vec::new(),
            LockState::LockedExcept { accepted } => accepted.iter().collect(),
            LockState::NotLocked { open, accepted } => open.iter().chain(accepted).collect(),
        };
        let leaves = |gap: &&Gap| match gap {
            Gap::DefaultBranchNotLocked { branch: b }
            | Gap::PublishingBranchOutside { branch: b } => b == branch,
            Gap::NotEnforced {
                uncovered: ProtectedRef::Branch(b),
                ..
            }
            | Gap::ExcludedRef {
                uncovered: ProtectedRef::Branch(b),
                ..
            } => b == branch,
            _ => false,
        };
        if gaps.iter().any(leaves) {
            Ruleset::None
        } else {
            Ruleset::Protects
        }
    }

    /// The ruleset a merge ask shows for request 12 of `repo` into `base`, read over the lock
    /// scene `text` and the request's own read; every exchange of the scene is asked for.
    pub(super) fn ask(kind: &str, repo: &str, text: &str, base: &str) -> Ruleset {
        let mut recording: Value = serde_json::from_str(text).unwrap();
        let request = request(kind, repo, base);
        recording["exchanges"].as_array_mut().unwrap().push(request);
        let recorded = Arc::new(Recorded::parse(&recording.to_string()).unwrap());
        let backend = Forge::default_of(self::kind(kind)).backend_over(recorded.clone());

        let read = purlis_core::mergehold::read(
            Arc::from(backend),
            repo,
            12,
            std::time::Duration::from_secs(20),
            40,
        )
        .expect("the request's head was read");

        assert_eq!(read.at.base, base);
        let unspent: Vec<String> = recorded
            .unspent()
            .iter()
            .map(|call| format!("{call:?}"))
            .collect();
        assert!(
            unspent.is_empty(),
            "the merge ask did not read the lock's exchanges: {unspent:?}"
        );
        read.facts.ruleset
    }

    /// The forge's answer to request 12's read, into `base`.
    pub(super) fn request(kind: &str, repo: &str, base: &str) -> Value {
        let (path, out) = match kind {
            "github" => (
                format!("repos/{repo}/pulls/12"),
                json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
                       "head": {"sha": SHA},
                       "base": {"ref": base, "repo": {"allow_merge_commit": true}}}),
            ),
            _ => (
                format!("projects/{}/merge_requests/12", repo.replace('/', "%2F")),
                json!({"iid": 12, "title": "Add the parser", "author": {"username": "octo"},
                       "sha": SHA, "target_branch": base}),
            ),
        };
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": {"code": 0, "out": out.to_string(), "err": "", "status": 200}})
    }
}
