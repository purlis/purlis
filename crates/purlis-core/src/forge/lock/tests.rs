// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One row per gap of #7207's acceptance list, each read from recorded facts: the section 8 setup
//! (the person alone, `pull_request` on branches, `always` on tags), changed in one place.

use super::*;

const PERSON: &str = "the-person";

fn person(mode: BypassMode) -> Bypass {
    Bypass {
        actor: Actor::User(PERSON.to_owned()),
        mode,
    }
}

fn branches(bypass: Vec<Bypass>) -> Ruleset {
    Ruleset {
        name: "purlis: protected branches".to_owned(),
        level: Level::Repository,
        target: Target::Branch,
        enforcement: Enforcement::Active,
        restricts_updates: true,
        include: vec![
            "~DEFAULT_BRANCH".to_owned(),
            "refs/heads/nightly".to_owned(),
            "refs/heads/release/*".to_owned(),
        ],
        exclude: vec![],
        bypass: Some(bypass),
    }
}

fn tags(bypass: Vec<Bypass>) -> Ruleset {
    Ruleset {
        name: "purlis: tags".to_owned(),
        level: Level::Repository,
        target: Target::Tag,
        enforcement: Enforcement::Active,
        restricts_updates: true,
        include: vec!["~ALL".to_owned()],
        exclude: vec![],
        bypass: Some(bypass),
    }
}

/// Section 8's setup: the person alone may bypass, by pull request on branches, always on tags.
fn the_person_alone() -> Protection {
    Protection {
        default_branch: "main".to_owned(),
        publishing_branches: vec!["nightly".to_owned(), "release/1.0".to_owned()],
        rulesets: vec![
            branches(vec![person(BypassMode::PullRequest)]),
            tags(vec![person(BypassMode::Always)]),
        ],
        classic: vec![],
        sign_in_can_bypass: None,
    }
}

/// No one may bypass, and the forge says the sign-in cannot.
fn no_one() -> Protection {
    Protection {
        rulesets: vec![branches(vec![]), tags(vec![])],
        sign_in_can_bypass: Some(false),
        ..the_person_alone()
    }
}

fn facts(protection: Protection) -> Facts {
    Facts {
        repo: "owner/repo".to_owned(),
        who_acts: SignIn {
            login: PERSON.to_owned(),
        },
        read: Ok(protection),
    }
}

fn lock(protection: Protection) -> Lock {
    read(&facts(protection), &[])
}

/// The gaps left open, where the state is not locked.
fn open(protection: Protection) -> Vec<Gap> {
    match lock(protection).state {
        LockState::NotLocked { open, .. } => open,
        other => panic!("expected not locked, read {other:?}"),
    }
}

#[test]
fn the_person_alone_by_pull_request_on_branches_and_always_on_tags_reads_locked_with_the_person_named()
 {
    assert_eq!(
        lock(the_person_alone()).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass]
        }
    );
}

#[test]
fn where_the_person_can_bypass_the_route_and_the_press_are_named_the_boundary() {
    assert_eq!(
        Gap::PersonCanBypass.boundary(),
        Some(Boundary::RouteAllowlistAndPress)
    );
    assert_eq!(
        Gap::OtherBypassActor {
            ruleset: "r".to_owned(),
            actor: Actor::Team("t".to_owned())
        }
        .boundary(),
        None
    );
}

#[test]
fn the_forge_saying_the_sign_in_can_bypass_names_the_person_with_no_list_naming_them() {
    let protection = Protection {
        sign_in_can_bypass: Some(true),
        ..no_one()
    };
    assert_eq!(
        lock(protection).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass]
        }
    );
}

#[test]
fn rulesets_no_one_bypasses_read_locked() {
    assert_eq!(lock(no_one()).state, LockState::Locked);
}

#[test]
fn every_state_names_who_acts_the_persons_sign_in() {
    let who = SignIn {
        login: PERSON.to_owned(),
    };
    let unread = Facts {
        read: Err("needs admin".to_owned()),
        ..facts(no_one())
    };
    let not_locked = Protection {
        rulesets: vec![],
        ..no_one()
    };
    for lock in [
        lock(no_one()),
        lock(the_person_alone()),
        lock(not_locked),
        read(&unread, &[]),
    ] {
        assert_eq!(lock.who_acts, who, "{:?}", lock.state);
    }
}

#[test]
fn an_excluded_branch_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[0]
        .exclude
        .push("refs/heads/nightly".to_owned());
    assert_eq!(
        open(protection),
        [Gap::ExcludedRef {
            ruleset: "purlis: protected branches".to_owned(),
            pattern: "refs/heads/nightly".to_owned(),
        }]
    );
}

#[test]
fn an_excluded_tag_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[1]
        .exclude
        .push("refs/tags/nightly-*".to_owned());
    assert_eq!(
        open(protection),
        [Gap::ExcludedRef {
            ruleset: "purlis: tags".to_owned(),
            pattern: "refs/tags/nightly-*".to_owned(),
        }]
    );
}

#[test]
fn an_integration_on_the_bypass_list_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[0]
        .bypass
        .as_mut()
        .unwrap()
        .push(Bypass {
            actor: Actor::Integration("some-app".to_owned()),
            mode: BypassMode::Always,
        });
    assert_eq!(
        open(protection),
        [Gap::OtherBypassActor {
            ruleset: "purlis: protected branches".to_owned(),
            actor: Actor::Integration("some-app".to_owned()),
        }]
    );
}

#[test]
fn an_exempt_bypass_reads_not_locked_even_for_the_person() {
    let mut protection = the_person_alone();
    protection.rulesets[1].bypass = Some(vec![person(BypassMode::Exempt)]);
    assert_eq!(
        open(protection),
        [Gap::ExemptBypass {
            ruleset: "purlis: tags".to_owned(),
            actor: Actor::User(PERSON.to_owned()),
        }]
    );
}

#[test]
fn a_disabled_ruleset_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[0].enforcement = Enforcement::Disabled;
    assert_eq!(
        open(protection),
        [Gap::NotEnforced {
            ruleset: "purlis: protected branches".to_owned(),
            enforcement: Enforcement::Disabled,
        }]
    );
}

#[test]
fn a_ruleset_in_evaluate_mode_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[1].enforcement = Enforcement::Evaluate;
    assert_eq!(
        open(protection),
        [Gap::NotEnforced {
            ruleset: "purlis: tags".to_owned(),
            enforcement: Enforcement::Evaluate,
        }]
    );
}

#[test]
fn a_publishing_branch_outside_the_pattern_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.publishing_branches.push("gh-pages".to_owned());
    assert_eq!(
        open(protection),
        [Gap::PublishingBranchOutside {
            branch: "gh-pages".to_owned()
        }]
    );
}

#[test]
fn a_double_star_matches_one_level_as_github_reads_it() {
    let mut protection = the_person_alone();
    protection.rulesets[0].include = vec![
        "~DEFAULT_BRANCH".to_owned(),
        "refs/heads/nightly".to_owned(),
        "refs/heads/release/**".to_owned(),
    ];
    protection
        .publishing_branches
        .push("release/2/rc".to_owned());
    assert_eq!(
        open(protection),
        [Gap::PublishingBranchOutside {
            branch: "release/2/rc".to_owned()
        }]
    );
}

#[test]
fn a_default_branch_no_ruleset_targets_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[0].include.remove(0);
    assert_eq!(
        open(protection),
        [Gap::DefaultBranchNotLocked {
            branch: "main".to_owned()
        }]
    );
}

#[test]
fn a_ruleset_that_does_not_restrict_updates_locks_nothing() {
    let mut protection = the_person_alone();
    protection.rulesets[1].restricts_updates = false;
    assert_eq!(open(protection), [Gap::TagsNotLocked]);
}

#[test]
fn a_user_bypass_of_another_user_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[0].bypass = Some(vec![Bypass {
        actor: Actor::User("someone-else".to_owned()),
        mode: BypassMode::PullRequest,
    }]);
    assert_eq!(
        open(protection),
        [Gap::OtherBypassActor {
            ruleset: "purlis: protected branches".to_owned(),
            actor: Actor::User("someone-else".to_owned()),
        }]
    );
}

#[test]
fn a_team_a_deploy_key_an_org_admin_or_a_role_on_the_bypass_list_reads_not_locked() {
    for actor in [
        Actor::Team("maintainers".to_owned()),
        Actor::DeployKey,
        Actor::OrganizationAdmin,
        Actor::RepositoryRole("maintain".to_owned()),
    ] {
        let mut protection = the_person_alone();
        protection.rulesets[0].bypass = Some(vec![Bypass {
            actor: actor.clone(),
            mode: BypassMode::Always,
        }]);
        assert_eq!(
            open(protection),
            [Gap::OtherBypassActor {
                ruleset: "purlis: protected branches".to_owned(),
                actor,
            }]
        );
    }
}

#[test]
fn classic_protection_with_a_bypasser_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.classic.push(ClassicProtection {
        branch: "main".to_owned(),
        bypass: vec![Actor::Team("release".to_owned())],
    });
    assert_eq!(
        open(protection),
        [Gap::ClassicProtectionBypass {
            branch: "main".to_owned(),
            actor: Actor::Team("release".to_owned()),
        }]
    );
}

#[test]
fn an_organization_ruleset_layered_on_a_branch_is_read_with_its_own_bypass_list() {
    let mut protection = the_person_alone();
    let mut org = branches(vec![Bypass {
        actor: Actor::OrganizationAdmin,
        mode: BypassMode::Always,
    }]);
    org.name = "org: everything".to_owned();
    org.level = Level::Organization;
    org.include = vec!["~ALL".to_owned()];
    protection.rulesets.push(org);
    assert_eq!(
        open(protection),
        [Gap::OtherBypassActor {
            ruleset: "org: everything".to_owned(),
            actor: Actor::OrganizationAdmin,
        }]
    );
}

#[test]
fn an_organization_ruleset_whose_bypass_list_was_not_shown_reads_not_locked() {
    let mut protection = the_person_alone();
    let mut org = branches(vec![]);
    org.name = "org: everything".to_owned();
    org.level = Level::Organization;
    org.bypass = None;
    protection.rulesets.push(org);
    assert_eq!(
        open(protection),
        [Gap::OrganizationRulesetUnread {
            ruleset: "org: everything".to_owned(),
        }]
    );
}

#[test]
fn a_repository_ruleset_whose_bypass_list_was_not_shown_cannot_be_read() {
    let mut protection = the_person_alone();
    protection.rulesets[0].bypass = None;
    assert!(matches!(
        lock(protection).state,
        LockState::CannotRead(why) if why.contains("purlis: protected branches")
    ));
}

#[test]
fn rulesets_that_could_not_be_read_read_cannot_read() {
    let unread = Facts {
        read: Err("reading the rulesets needs admin".to_owned()),
        ..facts(no_one())
    };
    assert_eq!(
        read(&unread, &[]).state,
        LockState::CannotRead("reading the rulesets needs admin".to_owned())
    );
}

#[test]
fn the_release_dispatch_and_retarget_residuals_are_shown_and_never_move_the_state() {
    for (lock, state) in [
        (lock(no_one()), "locked"),
        (lock(the_person_alone()), "locked except"),
        (
            lock(Protection {
                rulesets: vec![],
                ..no_one()
            }),
            "not locked",
        ),
    ] {
        for residual in [
            Residual::ReleaseDelete,
            Residual::DraftOnExistingTag,
            Residual::ReleaseNotesEdit,
            Residual::RepositoryDispatch,
            Residual::RetargetBase,
        ] {
            assert!(
                lock.residuals().contains(&residual),
                "{state}: {residual:?}"
            );
        }
    }
    assert_eq!(lock(no_one()).state, LockState::Locked);
}

#[test]
fn a_gap_the_person_accepted_reads_locked_except_and_a_new_gap_does_not() {
    let mut protection = the_person_alone();
    protection.publishing_branches.push("gh-pages".to_owned());
    let gh_pages = Gap::PublishingBranchOutside {
        branch: "gh-pages".to_owned(),
    };
    assert_eq!(
        read(&facts(protection.clone()), std::slice::from_ref(&gh_pages)).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass, gh_pages.clone()]
        }
    );
    protection.publishing_branches.push("dev".to_owned());
    assert_eq!(
        read(&facts(protection), std::slice::from_ref(&gh_pages)).state,
        LockState::NotLocked {
            open: vec![Gap::PublishingBranchOutside {
                branch: "dev".to_owned()
            }],
            accepted: vec![Gap::PersonCanBypass, gh_pages],
        }
    );
}
