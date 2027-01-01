// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One row per gap of #7207's acceptance list, each read from recorded facts: the section 8 setup
//! (the person alone, `pull_request` on branches, `always` on tags), changed in one place.

use super::*;

const PERSON: &str = "the-person";

/// The forge's id of the person's user.
const PERSON_ID: u64 = 1;

/// A user on a bypass list, by the forge's id, shown as `name`.
fn user(id: u64, name: &str) -> Actor {
    Actor::User(Named {
        id,
        name: name.to_owned(),
    })
}

fn person(mode: BypassMode) -> Bypass {
    Bypass {
        actor: user(PERSON_ID, PERSON),
        mode,
    }
}

fn branches(bypass: Vec<Bypass>) -> Ruleset {
    Ruleset {
        id: RulesetId::Id(1),
        name: "purlis: protected branches".to_owned(),
        level: Level::Repository,
        target: Target::Branch,
        enforcement: Enforcement::Active,
        rules: RefRules::ALL,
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
        id: RulesetId::Id(2),
        name: "purlis: tags".to_owned(),
        level: Level::Repository,
        target: Target::Tag,
        enforcement: Enforcement::Active,
        rules: RefRules::ALL,
        include: vec!["~ALL".to_owned()],
        exclude: vec![],
        bypass: Some(bypass),
    }
}

/// An app on a bypass list, by GitHub's id.
fn some_app() -> Actor {
    Actor::Integration(Named {
        id: 15368,
        name: "some-app".to_owned(),
    })
}

fn team(id: u64, name: &str) -> Actor {
    Actor::Team(Named {
        id,
        name: name.to_owned(),
    })
}

/// Section 8's setup: the person alone may bypass, by pull request on branches, always on tags.
fn the_person_alone() -> Protection {
    Protection {
        repo_id: 1000,
        default_branch: "main".to_owned(),
        publishing_branches: vec!["nightly".to_owned(), "release/1.0".to_owned()],
        rulesets: vec![
            branches(vec![person(BypassMode::PullRequest)]),
            tags(vec![person(BypassMode::Always)]),
        ],
        classic: vec![],
        sign_in_can_bypass: None,
        checks_bypassed: Vec::new(),
        checks_bypass_unsaid: Vec::new(),
        ci: None,
        roles_only: false,
        unread_group_rules: None,
        nested_tags_unconfirmed: false,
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
            id: PERSON_ID,
        },
        read: Ok(protection),
        passing: false,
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
            ruleset: branches(vec![]).named(),
            covers: branches(vec![]).covers("main"),
            actor: team(7, "t"),
            mode: BypassMode::Always,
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
        id: PERSON_ID,
    };
    let unread = Facts {
        read: Err("needs admin".to_owned()),
        passing: false,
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
            ruleset: branches(vec![]).named(),
            pattern: "refs/heads/nightly".to_owned(),
            uncovered: ProtectedRef::Branch("nightly".to_owned()),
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
            ruleset: tags(vec![]).named(),
            pattern: "refs/tags/nightly-*".to_owned(),
            uncovered: ProtectedRef::Tags,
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
            actor: some_app(),
            mode: BypassMode::Always,
        });
    assert_eq!(
        open(protection),
        [Gap::OtherBypassActor {
            ruleset: branches(vec![]).named(),
            covers: branches(vec![]).covers("main"),
            actor: some_app(),
            mode: BypassMode::Always,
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
            ruleset: tags(vec![]).named(),
            covers: tags(vec![]).covers("main"),
            actor: user(PERSON_ID, PERSON),
        }]
    );
}

#[test]
fn a_disabled_ruleset_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[0].enforcement = Enforcement::Disabled;
    assert_eq!(
        open(protection),
        ["main", "nightly", "release/1.0"].map(|branch| Gap::NotEnforced {
            ruleset: branches(vec![]).named(),
            enforcement: Enforcement::Disabled,
            uncovered: ProtectedRef::Branch(branch.to_owned()),
        })
    );
}

#[test]
fn a_ruleset_in_evaluate_mode_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[1].enforcement = Enforcement::Evaluate;
    assert_eq!(
        open(protection),
        [Gap::NotEnforced {
            ruleset: tags(vec![]).named(),
            enforcement: Enforcement::Evaluate,
            uncovered: ProtectedRef::Tags,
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
    protection.rulesets[1].rules.update = false;
    assert_eq!(open(protection), [Gap::TagsNotLocked]);
}

/// The branch ruleset with only `rules`, the tag ruleset whole.
fn branches_with(rules: RefRules) -> Vec<Gap> {
    let mut protection = the_person_alone();
    protection.rulesets[0].rules = rules;
    open(protection)
}

/// The tag ruleset with only `rules`, the branch ruleset whole.
fn tags_with(rules: RefRules) -> Vec<Gap> {
    let mut protection = the_person_alone();
    protection.rulesets[1].rules = rules;
    open(protection)
}

fn every_branch_uncovered() -> Vec<Gap> {
    vec![
        Gap::DefaultBranchNotLocked {
            branch: "main".to_owned(),
        },
        Gap::PublishingBranchOutside {
            branch: "nightly".to_owned(),
        },
        Gap::PublishingBranchOutside {
            branch: "release/1.0".to_owned(),
        },
    ]
}

fn the_publishing_branches_uncovered() -> Vec<Gap> {
    every_branch_uncovered().split_off(1)
}

#[test]
fn a_branch_ruleset_that_restricts_only_updates_locks_no_branch() {
    let rules = RefRules {
        update: true,
        ..RefRules::default()
    };
    assert_eq!(branches_with(rules), every_branch_uncovered());
}

#[test]
fn a_branch_ruleset_that_does_not_restrict_deletions_locks_no_branch() {
    let rules = RefRules {
        deletion: false,
        ..RefRules::ALL
    };
    assert_eq!(branches_with(rules), every_branch_uncovered());
}

#[test]
fn a_branch_ruleset_that_does_not_restrict_updates_locks_no_branch() {
    let rules = RefRules {
        update: false,
        ..RefRules::ALL
    };
    assert_eq!(branches_with(rules), every_branch_uncovered());
}

/// The default branch always exists, so it is locked without creations restricted; a
/// publishing branch can be made where none was, so it is not.
#[test]
fn a_branch_ruleset_that_does_not_restrict_creations_locks_the_default_branch_alone() {
    let rules = RefRules {
        creation: false,
        ..RefRules::ALL
    };
    assert_eq!(branches_with(rules), the_publishing_branches_uncovered());
}

#[test]
fn a_tag_ruleset_that_restricts_only_updates_reads_tags_not_locked() {
    let rules = RefRules {
        update: true,
        ..RefRules::default()
    };
    assert_eq!(tags_with(rules), [Gap::TagsNotLocked]);
}

#[test]
fn a_tag_ruleset_that_restricts_updates_and_deletions_but_not_creations_reads_tags_not_locked() {
    let rules = RefRules {
        creation: false,
        ..RefRules::ALL
    };
    assert_eq!(tags_with(rules), [Gap::TagsNotLocked]);
}

#[test]
fn a_tag_ruleset_that_does_not_restrict_deletions_reads_tags_not_locked() {
    let rules = RefRules {
        deletion: false,
        ..RefRules::ALL
    };
    assert_eq!(tags_with(rules), [Gap::TagsNotLocked]);
}

#[test]
fn a_user_bypass_of_another_user_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.rulesets[0].bypass = Some(vec![Bypass {
        actor: user(2, "someone-else"),
        mode: BypassMode::PullRequest,
    }]);
    assert_eq!(
        open(protection),
        [Gap::OtherBypassActor {
            ruleset: branches(vec![]).named(),
            covers: branches(vec![]).covers("main"),
            actor: user(2, "someone-else"),
            mode: BypassMode::PullRequest,
        }]
    );
}

/// #9449: the person is the user with the sign-in's id. Another user who carries the person's
/// login (a login given up and taken, or GitHub classic protection naming users by login) is
/// someone else, on a ruleset's bypass list and on classic protection's.
#[test]
fn another_user_with_the_persons_login_is_not_the_person() {
    let impostor = || user(PERSON_ID + 1, PERSON);
    let mut protection = the_person_alone();
    protection.rulesets[0].bypass = Some(vec![Bypass {
        actor: impostor(),
        mode: BypassMode::PullRequest,
    }]);
    assert_eq!(
        open(protection),
        [Gap::OtherBypassActor {
            ruleset: branches(vec![]).named(),
            covers: branches(vec![]).covers("main"),
            actor: impostor(),
            mode: BypassMode::PullRequest,
        }]
    );
    assert_eq!(
        open(with_classic(ClassicList::PushRestriction, impostor())),
        [Gap::ClassicProtectionBypass {
            branch: "main".to_owned(),
            list: ClassicList::PushRestriction,
            actor: impostor(),
        }]
    );
}

/// The person renamed is still the person: the id is who they are.
#[test]
fn the_person_under_another_login_is_still_the_person() {
    let mut protection = the_person_alone();
    protection.rulesets[0].bypass = Some(vec![Bypass {
        actor: user(PERSON_ID, "the-person-renamed"),
        mode: BypassMode::PullRequest,
    }]);
    assert_eq!(
        lock(protection).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass]
        }
    );
}

#[test]
fn a_team_a_deploy_key_an_org_admin_or_a_role_on_the_bypass_list_reads_not_locked() {
    for actor in [
        team(11, "maintainers"),
        Actor::DeployKey(9),
        Actor::EveryDeployKey(vec![3, 4]),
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
                ruleset: branches(vec![]).named(),
                covers: branches(vec![]).covers("main"),
                actor,
                mode: BypassMode::Always,
            }]
        );
    }
}

#[test]
fn classic_protection_with_a_bypasser_reads_not_locked() {
    let mut protection = the_person_alone();
    protection.classic.push(ClassicProtection {
        branch: "main".to_owned(),
        bypass: vec![ClassicBypass {
            list: ClassicList::PushRestriction,
            actor: team(12, "release"),
        }],
    });
    assert_eq!(
        open(protection),
        [Gap::ClassicProtectionBypass {
            branch: "main".to_owned(),
            list: ClassicList::PushRestriction,
            actor: team(12, "release"),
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
    org.id = RulesetId::Id(3);
    org.name = "org: everything".to_owned();
    org.level = Level::Organization;
    org.include = vec!["~ALL".to_owned()];
    protection.rulesets.push(org.clone());
    assert_eq!(
        open(protection),
        [Gap::OtherBypassActor {
            ruleset: org.named(),
            covers: org.covers("main"),
            actor: Actor::OrganizationAdmin,
            mode: BypassMode::Always,
        }]
    );
}

#[test]
fn an_organization_ruleset_whose_bypass_list_was_not_shown_reads_not_locked() {
    let mut protection = the_person_alone();
    let mut org = branches(vec![]);
    org.id = RulesetId::Id(3);
    org.name = "org: everything".to_owned();
    org.level = Level::Organization;
    org.bypass = None;
    protection.rulesets.push(org.clone());
    assert_eq!(
        open(protection),
        [Gap::OrganizationRulesetUnread {
            ruleset: org.named(),
            covers: org.covers("main"),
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
        passing: false,
        ..facts(no_one())
    };
    assert_eq!(
        read(&unread, &[]).state,
        LockState::CannotRead("reading the rulesets needs admin".to_owned())
    );
}

#[test]
fn the_release_auto_merge_dispatch_and_retarget_residuals_are_shown_and_never_move_the_state() {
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
            Residual::AutoMergeEnable,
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

// GitHub reads a ref pattern with Ruby's `File.fnmatch(pattern, ref, File::FNM_PATHNAME)`. Each
// row below is what Ruby answers for the pattern against the full ref.

/// The lock where the branch ruleset's include is the default branch and `pattern`, and
/// `branch` publishes (the default branch is `trunk`, so `main` is an ordinary branch here).
fn included(pattern: &str, branch: &str) -> LockState {
    let mut protection = the_person_alone();
    protection.default_branch = "trunk".to_owned();
    protection.publishing_branches = vec![branch.to_owned()];
    protection.rulesets[0].include = vec!["~DEFAULT_BRANCH".to_owned(), pattern.to_owned()];
    lock(protection).state
}

/// Asserts that `pattern` targets `branch`, as Ruby's fnmatch reads it.
fn assert_included(pattern: &str, branch: &str) {
    assert_eq!(
        included(pattern, branch),
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass]
        },
        "{pattern} should target {branch}"
    );
}

/// The lock where the branch ruleset includes every branch and excludes `pattern`, and `branch`
/// publishes.
fn excluded(pattern: &str, branch: &str) -> LockState {
    let mut protection = the_person_alone();
    protection.default_branch = "trunk".to_owned();
    protection.publishing_branches = vec![branch.to_owned()];
    protection.rulesets[0].include = vec!["~ALL".to_owned()];
    protection.rulesets[0].exclude = vec![pattern.to_owned()];
    lock(protection).state
}

/// Asserts that `pattern`, as an exclude, takes `branch` out of the ruleset (it may take the
/// default branch too).
fn assert_excluded(pattern: &str, branch: &str) {
    let LockState::NotLocked { open, .. } = excluded(pattern, branch) else {
        panic!("{pattern} should exclude {branch}");
    };
    let gap = Gap::ExcludedRef {
        ruleset: branches(vec![]).named(),
        pattern: pattern.to_owned(),
        uncovered: ProtectedRef::Branch(branch.to_owned()),
    };
    assert!(
        open.contains(&gap),
        "{pattern} should exclude {branch}: {open:?}"
    );
}

#[test]
fn a_double_star_opening_a_segment_matches_no_directory_on_include() {
    assert_included("refs/heads/release/**/*", "release/1.0");
}

#[test]
fn a_double_star_under_refs_heads_matches_a_top_level_branch_on_include() {
    assert_included("refs/heads/**/*", "main");
}

#[test]
fn a_double_star_opening_a_segment_matches_many_directories_on_include() {
    assert_included("refs/heads/live/**/*", "live/a/b/c");
}

#[test]
fn a_trailing_double_star_matches_one_level_only() {
    assert_eq!(
        included("refs/heads/live/**", "live/a/b"),
        LockState::NotLocked {
            open: vec![Gap::PublishingBranchOutside {
                branch: "live/a/b".to_owned()
            }],
            accepted: vec![Gap::PersonCanBypass],
        }
    );
}

#[test]
fn a_double_star_opening_a_segment_matches_no_directory_on_exclude() {
    assert_excluded("refs/heads/release/**/*", "release/1.0");
}

#[test]
fn a_double_star_under_refs_heads_matches_a_top_level_branch_on_exclude() {
    assert_excluded("refs/heads/**/*", "main");
}

#[test]
fn a_double_star_opening_a_segment_matches_many_directories_on_exclude() {
    assert_excluded("refs/heads/live/**/*", "live/a/b/c");
}

#[test]
fn a_double_star_inside_a_segment_is_one_star_and_a_later_one_still_recurses_on_exclude() {
    assert_excluded("refs/heads/qa**/**/*", "qa1/y");
}

#[test]
fn an_exclude_is_matched_against_the_full_ref() {
    assert_excluded("refs/**/*", "main");
}

#[test]
fn an_exclude_that_does_not_parse_excludes() {
    let LockState::NotLocked { open, .. } = excluded("refs/heads/[", "nightly") else {
        panic!("an exclude that does not parse should not read locked");
    };
    assert_eq!(
        open,
        ["nightly", "trunk"].map(|branch| Gap::ExcludedRef {
            ruleset: branches(vec![]).named(),
            pattern: "refs/heads/[".to_owned(),
            uncovered: ProtectedRef::Branch(branch.to_owned()),
        })
    );
}

#[test]
fn an_include_that_does_not_parse_targets_nothing() {
    assert_eq!(
        included("refs/heads/[", "nightly"),
        LockState::NotLocked {
            open: vec![Gap::PublishingBranchOutside {
                branch: "nightly".to_owned()
            }],
            accepted: vec![Gap::PersonCanBypass],
        }
    );
}

/// Asserts that `pattern`, as an include, does not target `branch`.
fn assert_not_included(pattern: &str, branch: &str) {
    assert_eq!(
        included(pattern, branch),
        LockState::NotLocked {
            open: vec![Gap::PublishingBranchOutside {
                branch: branch.to_owned()
            }],
            accepted: vec![Gap::PersonCanBypass],
        },
        "{pattern} should not target {branch}"
    );
}

/// Asserts that `pattern`, as an exclude, takes nothing out of the ruleset.
fn assert_not_excluded(pattern: &str, branch: &str) {
    assert_eq!(
        excluded(pattern, branch),
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass]
        },
        "{pattern} should not exclude {branch}"
    );
}

#[test]
fn a_pattern_ending_in_a_slash_targets_no_branch_on_include() {
    assert_not_included("refs/heads/**/", "main");
}

#[test]
fn a_pattern_ending_in_a_slash_excludes_no_branch_on_exclude() {
    assert_not_excluded("refs/heads/**/", "main");
}

#[test]
fn a_caret_negated_class_is_not_read_as_a_literal_on_include() {
    assert_not_included("refs/heads/[^m]ain", "main");
}

#[test]
fn a_class_opening_with_a_bracket_is_not_read_as_a_literal_on_include() {
    assert_not_included("refs/heads/[]m]ain", "main");
}

#[test]
fn a_caret_negated_class_is_not_read_as_a_literal_on_exclude() {
    assert_excluded("refs/heads/[^x]ain", "main");
}

#[test]
fn a_backslash_is_not_read_as_a_literal_on_include() {
    assert_not_included("refs/heads/m\\ain", "main");
}

#[test]
fn a_backslash_is_not_read_as_a_literal_on_exclude() {
    assert_excluded("refs/heads/m\\ain", "main");
}

/// (pattern, ref, Ruby's `File.fnmatch(pattern, ref, File::FNM_PATHNAME)`), from Ruby 2.6. Each
/// class where the `glob` crate and Ruby once disagreed, and the ones they agree on.
const RUBY_FNMATCH: &[(&str, &str, bool)] = &[
    ("refs/heads/**/", "refs/heads/main", false),
    ("refs/heads/**/", "refs/heads/release/1.0", false),
    ("refs/heads/release/**/", "refs/heads/release/1.0", false),
    ("**/", "refs/heads/main", false),
    ("*/**/", "refs/heads/main", false),
    ("refs/heads/[^m]ain", "refs/heads/main", false),
    ("refs/heads/[^m]ain", "refs/heads/xain", true),
    ("refs/heads/[^x]ain", "refs/heads/main", true),
    ("refs/heads/[]m]ain", "refs/heads/main", false),
    ("refs/heads/m\\ain", "refs/heads/main", true),
    ("refs/heads/\\main", "refs/heads/main", true),
    ("refs/heads/**/*", "refs/heads/main", true),
    ("refs/heads/**/*", "refs/heads/a/b/c", true),
    ("refs/heads/release/**/*", "refs/heads/release/1.0", true),
    ("refs/heads/live/**", "refs/heads/live/a", true),
    ("refs/heads/live/**", "refs/heads/live/a/b", false),
    ("refs/heads/qa**/**/*", "refs/heads/qa1/y", true),
    ("refs/heads/qa**/**/*", "refs/heads/qa1", false),
    ("refs/**/*", "refs/heads/main", true),
    ("refs/*", "refs/heads/main", false),
    ("refs/heads/*", "refs/heads/a/b", false),
    ("refs/heads/[abc]ain", "refs/heads/main", false),
    ("refs/heads/[abc]ain", "refs/heads/bain", true),
    ("refs/heads/[!m]ain", "refs/heads/main", false),
    ("refs/heads/[!m]ain", "refs/heads/xain", true),
    ("refs/heads/ma?n", "refs/heads/main", true),
    ("refs/heads/ma?n", "refs/heads/ma/n", false),
    ("refs/heads/Main", "refs/heads/main", false),
];

#[test]
fn a_branch_pattern_answers_what_ruby_answers_or_declines_to_read() {
    let wrong: Vec<_> = RUBY_FNMATCH
        .iter()
        .filter_map(|&(pattern, git_ref, ruby)| {
            let branch = git_ref.strip_prefix("refs/heads/").expect("a branch ref");
            let ours = branch_matches(pattern, branch, "trunk");
            ours.is_some_and(|m| m != ruby)
                .then(|| format!("{pattern} {git_ref}: Ruby {ruby}, purlis {ours:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_tag_pattern_of_one_level_does_not_lock_every_tag() {
    let mut protection = the_person_alone();
    protection.rulesets[1].include = vec!["refs/tags/*".to_owned()];
    assert_eq!(open(protection), [Gap::TagsNotLocked]);
}

#[test]
fn a_trailing_double_star_tag_pattern_does_not_lock_every_tag() {
    let mut protection = the_person_alone();
    protection.rulesets[1].include = vec!["refs/tags/**".to_owned()];
    assert_eq!(open(protection), [Gap::TagsNotLocked]);
}

#[test]
fn a_recursive_tag_pattern_locks_every_tag() {
    let mut protection = the_person_alone();
    protection.rulesets[1].include = vec!["refs/tags/**/*".to_owned()];
    assert_eq!(
        lock(protection).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass]
        }
    );
}

#[test]
fn an_accepted_exclusion_does_not_hide_the_same_pattern_excluding_another_branch() {
    let mut protection = the_person_alone();
    protection.rulesets[0]
        .exclude
        .push("refs/heads/release/*".to_owned());
    let release = |branch: &str| Gap::ExcludedRef {
        ruleset: branches(vec![]).named(),
        pattern: "refs/heads/release/*".to_owned(),
        uncovered: ProtectedRef::Branch(branch.to_owned()),
    };
    let accepted = [release("release/1.0")];
    assert_eq!(
        read(&facts(protection.clone()), &accepted).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass, release("release/1.0")]
        }
    );
    protection
        .publishing_branches
        .push("release/2.0".to_owned());
    assert_eq!(
        read(&facts(protection), &accepted).state,
        LockState::NotLocked {
            open: vec![release("release/2.0")],
            accepted: vec![Gap::PersonCanBypass, release("release/1.0")],
        }
    );
}

#[test]
fn an_accepted_unenforced_ruleset_does_not_hide_it_leaving_another_branch_uncovered() {
    let mut protection = the_person_alone();
    protection.publishing_branches = vec![];
    protection.rulesets[0].enforcement = Enforcement::Evaluate;
    let evaluate = |branch: &str| Gap::NotEnforced {
        ruleset: branches(vec![]).named(),
        enforcement: Enforcement::Evaluate,
        uncovered: ProtectedRef::Branch(branch.to_owned()),
    };
    let accepted = [evaluate("main")];
    assert_eq!(
        read(&facts(protection.clone()), &accepted).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass, evaluate("main")]
        }
    );
    protection.publishing_branches.push("nightly".to_owned());
    assert_eq!(
        read(&facts(protection), &accepted).state,
        LockState::NotLocked {
            open: vec![evaluate("nightly")],
            accepted: vec![Gap::PersonCanBypass, evaluate("main")],
        }
    );
}

#[test]
fn an_accepted_bypass_by_pull_request_does_not_hide_the_same_actor_bypassing_always() {
    let app = |mode: BypassMode| Bypass {
        actor: some_app(),
        mode,
    };
    let gap = |mode: BypassMode| Gap::OtherBypassActor {
        ruleset: branches(vec![]).named(),
        covers: branches(vec![]).covers("main"),
        actor: some_app(),
        mode,
    };
    let accepted = [gap(BypassMode::PullRequest)];
    let mut protection = the_person_alone();
    protection.rulesets[0]
        .bypass
        .as_mut()
        .unwrap()
        .push(app(BypassMode::PullRequest));
    assert_eq!(
        read(&facts(protection.clone()), &accepted).state,
        LockState::LockedExcept {
            accepted: vec![Gap::PersonCanBypass, gap(BypassMode::PullRequest)]
        }
    );
    protection.rulesets[0].bypass = Some(vec![
        person(BypassMode::PullRequest),
        app(BypassMode::Always),
    ]);
    assert_eq!(
        read(&facts(protection), &accepted).state,
        LockState::NotLocked {
            open: vec![gap(BypassMode::Always)],
            accepted: vec![Gap::PersonCanBypass],
        }
    );
}

#[test]
fn an_empty_default_branch_cannot_be_read() {
    let protection = Protection {
        default_branch: String::new(),
        ..no_one()
    };
    assert!(matches!(lock(protection).state, LockState::CannotRead(_)));
}

// #9434: an acceptance covers a gap only where the gap's identity is the same. Each row accepts
// every open gap of a setup, then changes the setup in one way.

/// [`the_person_alone`], with `actor` also past the branch ruleset, always.
fn with_bypass(actor: Actor) -> Protection {
    let mut protection = the_person_alone();
    protection.rulesets[0]
        .bypass
        .as_mut()
        .unwrap()
        .push(Bypass {
            actor,
            mode: BypassMode::Always,
        });
    protection
}

/// The gaps of `protection` left open with `accepted` held, or none where it reads locked
/// except them.
fn still_open(protection: Protection, accepted: &[Gap]) -> Vec<Gap> {
    match read(&facts(protection), accepted).state {
        LockState::NotLocked { open, .. } => open,
        LockState::LockedExcept { .. } => vec![],
        other => panic!("expected gaps, read {other:?}"),
    }
}

#[test]
fn an_acceptance_does_not_cover_a_ruleset_made_again_under_its_name_with_a_new_id() {
    let before = with_bypass(some_app());
    let accepted = open(before.clone());
    let mut remade = before;
    remade.rulesets[0].id = RulesetId::Id(9);
    assert_eq!(
        still_open(remade.clone(), &accepted),
        [Gap::OtherBypassActor {
            ruleset: remade.rulesets[0].named(),
            covers: remade.rulesets[0].covers("main"),
            actor: some_app(),
            mode: BypassMode::Always,
        }]
    );
}

/// The name is shown only: a ruleset renamed is the same ruleset, and the gap shows its new name.
#[test]
fn an_acceptance_covers_a_ruleset_renamed_and_the_gap_shows_the_new_name() {
    let before = with_bypass(some_app());
    let accepted = open(before.clone());
    let mut renamed = before;
    renamed.rulesets[0].name = "purlis: main and releases".to_owned();
    let LockState::LockedExcept { accepted: held } = read(&facts(renamed), &accepted).state else {
        panic!("a renamed ruleset keeps the person's acceptance");
    };
    assert!(held.iter().any(|gap| matches!(
        gap,
        Gap::OtherBypassActor { ruleset, .. } if ruleset.name == "purlis: main and releases"
    )));
}

#[test]
fn an_acceptance_does_not_cover_a_bypass_once_its_ruleset_covers_more_refs() {
    let mut before = with_bypass(some_app());
    before.rulesets[0].include = vec!["refs/heads/nightly".to_owned()];
    let accepted = open(before.clone());
    let mut widened = before;
    widened.rulesets[0]
        .include
        .push("~DEFAULT_BRANCH".to_owned());
    assert_eq!(
        still_open(widened.clone(), &accepted),
        [Gap::OtherBypassActor {
            ruleset: widened.rulesets[0].named(),
            covers: widened.rulesets[0].covers("main"),
            actor: some_app(),
            mode: BypassMode::Always,
        }]
    );
}

#[test]
fn an_acceptance_of_a_repository_ruleset_does_not_cover_an_organization_ruleset_of_its_name() {
    let before = with_bypass(some_app());
    let accepted = open(before.clone());
    let mut org = before;
    org.rulesets[0].level = Level::Organization;
    assert_eq!(
        still_open(org.clone(), &accepted),
        [Gap::OtherBypassActor {
            ruleset: org.rulesets[0].named(),
            covers: org.rulesets[0].covers("main"),
            actor: some_app(),
            mode: BypassMode::Always,
        }]
    );
}

#[test]
fn an_acceptance_of_a_team_covers_it_renamed_and_not_a_new_team_of_its_name() {
    let accepted = open(with_bypass(team(7, "core")));
    assert_eq!(still_open(with_bypass(team(7, "core-team")), &accepted), []);
    assert_eq!(
        still_open(with_bypass(team(8, "core")), &accepted),
        [Gap::OtherBypassActor {
            ruleset: branches(vec![]).named(),
            covers: branches(vec![]).covers("main"),
            actor: team(8, "core"),
            mode: BypassMode::Always,
        }]
    );
}

// #9449: what else a gap carries, so an acceptance does not cover a way past added later.

/// A deploy key bypass names every deploy key of the repo: a key that can write, added after
/// the person accepted, is a gap the person has not seen.
#[test]
fn an_acceptance_of_every_deploy_key_does_not_cover_a_write_key_added_later() {
    let accepted = open(with_bypass(Actor::EveryDeployKey(vec![3, 5])));
    assert_eq!(
        still_open(with_bypass(Actor::EveryDeployKey(vec![3, 5])), &accepted),
        []
    );
    assert_eq!(
        still_open(with_bypass(Actor::EveryDeployKey(vec![3, 4, 5])), &accepted),
        [Gap::OtherBypassActor {
            ruleset: branches(vec![]).named(),
            covers: branches(vec![]).covers("main"),
            actor: Actor::EveryDeployKey(vec![3, 4, 5]),
            mode: BypassMode::Always,
        }]
    );
}

/// A deploy key bypass accepted while the repo had no write key at all is not an acceptance of
/// the first one added: it reads open again.
#[test]
fn an_acceptance_of_every_deploy_key_while_there_were_none_does_not_cover_the_first() {
    let accepted = open(with_bypass(Actor::EveryDeployKey(vec![])));
    assert_eq!(
        still_open(with_bypass(Actor::EveryDeployKey(vec![])), &accepted),
        []
    );
    assert_eq!(
        still_open(with_bypass(Actor::EveryDeployKey(vec![7])), &accepted),
        [Gap::OtherBypassActor {
            ruleset: branches(vec![]).named(),
            covers: branches(vec![]).covers("main"),
            actor: Actor::EveryDeployKey(vec![7]),
            mode: BypassMode::Always,
        }]
    );
}

/// The steward's ruling of 2026-12-10: a gap of a ruleset on `~DEFAULT_BRANCH` covers the
/// branch it named when accepted, so a new default branch reads open again.
#[test]
fn an_acceptance_of_a_ruleset_on_the_default_branch_does_not_cover_a_new_default_branch() {
    let before = with_bypass(some_app());
    let accepted = open(before.clone());
    let mut moved = before;
    moved.default_branch = "trunk".to_owned();
    let covers = moved.rulesets[0].covers("trunk");
    assert_eq!(covers.default_branch.as_deref(), Some("trunk"));
    assert_eq!(
        still_open(moved.clone(), &accepted),
        [Gap::OtherBypassActor {
            ruleset: moved.rulesets[0].named(),
            covers,
            actor: some_app(),
            mode: BypassMode::Always,
        }]
    );
}

/// A ruleset that does not name `~DEFAULT_BRANCH` covers the same refs whatever the default
/// branch is, so its acceptance holds through a change of it.
#[test]
fn an_acceptance_of_a_ruleset_on_named_branches_covers_it_through_a_new_default_branch() {
    let mut before = with_bypass(some_app());
    before.rulesets[0].include = vec!["~ALL".to_owned()];
    let accepted = open(before.clone());
    let mut moved = before;
    moved.default_branch = "trunk".to_owned();
    assert_eq!(still_open(moved, &accepted), []);
}

/// [`the_person_alone`], with classic protection on `main` letting `actor` past by `list`.
fn with_classic(list: ClassicList, actor: Actor) -> Protection {
    let mut protection = the_person_alone();
    protection.classic.push(ClassicProtection {
        branch: "main".to_owned(),
        bypass: vec![ClassicBypass { list, actor }],
    });
    protection
}

#[test]
fn an_acceptance_of_a_classic_bypass_does_not_cover_the_same_actor_on_another_list() {
    let release = || team(12, "release");
    let accepted = open(with_classic(ClassicList::PullRequestAllowance, release()));
    assert_eq!(
        still_open(
            with_classic(ClassicList::PullRequestAllowance, release()),
            &accepted
        ),
        []
    );
    for list in [ClassicList::PushRestriction, ClassicList::AdminsNotEnforced] {
        assert_eq!(
            still_open(with_classic(list, release()), &accepted),
            [Gap::ClassicProtectionBypass {
                branch: "main".to_owned(),
                list,
                actor: release(),
            }]
        );
    }
}

/// A user is named by the forge's id: renamed, the same user keeps the acceptance and shows the
/// new login; another user given the old login does not.
#[test]
fn an_acceptance_of_a_user_covers_them_renamed_and_not_another_user_of_their_login() {
    let accepted = open(with_classic(
        ClassicList::PullRequestAllowance,
        user(42, "octocat"),
    ));
    let LockState::LockedExcept { accepted: held } = read(
        &facts(with_classic(
            ClassicList::PullRequestAllowance,
            user(42, "octocat-renamed"),
        )),
        &accepted,
    )
    .state
    else {
        panic!("a renamed user keeps the acceptance");
    };
    assert!(held.contains(&Gap::ClassicProtectionBypass {
        branch: "main".to_owned(),
        list: ClassicList::PullRequestAllowance,
        actor: user(42, "octocat-renamed"),
    }));
    assert_eq!(
        still_open(
            with_classic(ClassicList::PullRequestAllowance, user(43, "octocat")),
            &accepted
        )
        .len(),
        1
    );
}

/// **What the merge ask reads of a branch** (G6b, #9480): covered where no gap of the lock
/// leaves it uncovered, a bypass gap included; not covered where one does; and an error where
/// the lock cannot be read, or was not read for the branch, in words that say which.
#[test]
fn covers_branch_reads_each_branch_by_the_gaps_that_leave_it_uncovered() {
    let excluded = {
        let mut protection = the_person_alone();
        protection.rulesets[0]
            .exclude
            .push("refs/heads/nightly".to_owned());
        protection
    };
    let not_enforced = {
        let mut protection = no_one();
        protection.rulesets[0].enforcement = Enforcement::Evaluate;
        protection
    };
    let unread = Facts {
        read: Err("needs admin".to_owned()),
        passing: false,
        ..facts(no_one())
    };
    let rows: [(&str, Facts, &str, Result<bool, &str>); 9] = [
        (
            "locked, the default branch",
            facts(no_one()),
            "main",
            Ok(true),
        ),
        (
            "locked, a publishing branch",
            facts(no_one()),
            "nightly",
            Ok(true),
        ),
        (
            "the person may bypass: still covered",
            facts(the_person_alone()),
            "main",
            Ok(true),
        ),
        (
            "another branch excluded: this one covered",
            facts(excluded.clone()),
            "main",
            Ok(true),
        ),
        ("excluded", facts(excluded), "nightly", Ok(false)),
        (
            "a ruleset in evaluate mode",
            facts(not_enforced),
            "main",
            Ok(false),
        ),
        (
            "no ruleset at all",
            facts(Protection {
                rulesets: vec![],
                ..no_one()
            }),
            "main",
            Ok(false),
        ),
        (
            "not read for the branch",
            facts(no_one()),
            "feature",
            Err("was not read for the branch feature"),
        ),
        (
            "the lock cannot be read",
            unread,
            "main",
            Err("needs admin"),
        ),
    ];
    for (row, facts, branch, expected) in rows {
        let read = covers_branch(&facts, branch);
        match expected {
            Ok(covered) => assert_eq!(read, Ok(covered), "{row}"),
            Err(words) => {
                let said = read.expect_err(row);
                assert!(said.contains(words), "{row}: {said}");
            }
        }
    }
}

/// **The gaps a merge ask is bound to** (#9480): a loosening that leaves the base covered, such
/// as a team added to the bypass list, keeps [`covers_branch`] at covered, but is another digest
/// of the gaps, so a press made against the old one asks again. The same gaps are the same
/// digest, and a lock that cannot be read has none.
#[test]
fn a_loosening_that_keeps_the_base_covered_is_another_gaps_digest() {
    use crate::mergehold::gaps_digest;
    let before = facts(the_person_alone());
    let loosened = {
        let mut protection = the_person_alone();
        protection.rulesets[0].bypass = Some(vec![
            person(BypassMode::PullRequest),
            Bypass {
                actor: team(7, "deployers"),
                mode: BypassMode::PullRequest,
            },
        ]);
        facts(protection)
    };
    assert_eq!(covers_branch(&before, "main"), Ok(true));
    assert_eq!(covers_branch(&loosened, "main"), Ok(true), "still covered");
    assert_ne!(gaps_digest(&before), gaps_digest(&loosened));
    assert_eq!(
        gaps_digest(&before),
        gaps_digest(&facts(the_person_alone()))
    );
    assert_eq!(
        gaps_digest(&Facts {
            read: Err("needs admin".to_owned()),
            passing: false,
            ..facts(no_one())
        }),
        ""
    );
}

/// **A group's protected branch rules, unread, never read as locked** (#9436): rules no one
/// bypasses, in a project whose group may set rules of its own that let others push, leave it
/// not locked until the person accepts the gap; accepted, it reads locked but for it.
#[test]
fn a_project_whose_groups_branch_rules_are_unread_reads_not_locked_until_accepted() {
    let group = Named {
        id: 7,
        name: "acme".to_owned(),
    };
    let protection = Protection {
        unread_group_rules: Some(group.clone()),
        nested_tags_unconfirmed: false,
        ..no_one()
    };
    let gap = Gap::GroupBranchRulesUnread { group };
    assert_eq!(open(protection.clone()), vec![gap.clone()]);
    assert_eq!(
        read(&facts(protection), std::slice::from_ref(&gap)).state,
        LockState::LockedExcept {
            accepted: vec![gap.clone()]
        }
    );
    assert!(!gap.accepted_by_default());
}

/// #10785: whether the sign-in can bypass a rule that requires checks is said of the branch asked
/// of alone, from the rulesets of required checks and from classic protection not enforced for the
/// admin it is, and never of a lock that was not read. It raises no gap of the lock.
#[test]
fn a_sign_in_that_can_bypass_required_checks_is_said_of_the_branch_they_are_on() {
    let bypassed = Protection {
        checks_bypassed: vec!["main".to_owned()],
        ..no_one()
    };
    let bypassed = facts(bypassed);
    assert_eq!(read(&bypassed, &[]).state, LockState::Locked);
    assert_eq!(bypassed.skips_checks("main"), Some(true));
    assert_eq!(bypassed.skips_checks("nightly"), Some(false));

    let person = Actor::User(Named {
        id: PERSON_ID,
        name: PERSON.to_owned(),
    });
    let classic = |list, actor| facts(with_classic(list, actor));
    let main = |facts: Facts| facts.skips_checks("main");
    assert_eq!(
        main(classic(ClassicList::AdminsNotEnforced, person.clone())),
        Some(true)
    );
    let admins = Actor::RepositoryRole("admin".to_owned());
    for (list, actor) in [
        (ClassicList::AdminsNotEnforced, admins),
        (ClassicList::PushRestriction, person),
    ] {
        assert_eq!(main(classic(list, actor)), Some(false));
    }
    assert_eq!(main(facts(no_one())), Some(false));

    let unread = Facts {
        read: Err("HTTP 403".to_owned()),
        ..facts(no_one())
    };
    assert_eq!(unread.skips_checks("main"), None);
}

/// #10785: a ruleset applies to the branches its patterns name and do not exclude, while active.
#[test]
fn a_ruleset_applies_to_the_branches_its_patterns_name() {
    let on = |include: &str, exclude: &[&str]| Ruleset {
        include: vec![include.to_owned()],
        exclude: exclude.iter().map(|one| (*one).to_owned()).collect(),
        ..branches(vec![])
    };
    let applies = |ruleset: &Ruleset| applies_to(ruleset, "main", "main");
    assert!(applies(&on("~DEFAULT_BRANCH", &[])));
    assert!(applies(&on("~ALL", &["refs/heads/docs"])));
    assert!(!applies(&on("~ALL", &["refs/heads/main"])));
    assert!(!applies(&on("refs/heads/release/*", &[])));
    let off = Ruleset {
        enforcement: Enforcement::Disabled,
        ..on("~ALL", &[])
    };
    assert!(!applies(&off));
}
