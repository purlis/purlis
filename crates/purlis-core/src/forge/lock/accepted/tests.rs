// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::lock::{
    Actor, BypassMode, Covers, Level, LockState, Named, ProtectedRef, RulesetId, RulesetRef, Target,
};

fn api() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

/// GitHub's id of the repo at [`api`].
const API: u64 = 4242;

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn bot() -> Gap {
    Gap::OtherBypassActor {
        ruleset: RulesetRef {
            id: RulesetId::Id(101),
            level: Level::Repository,
            target: Target::Branch,
            name: "protected branches".to_owned(),
        },
        covers: Covers {
            include: vec!["~DEFAULT_BRANCH".to_owned()],
            exclude: vec![],
            default_branch: Some("main".to_owned()),
        },
        actor: Actor::Integration(Named {
            id: 15368,
            name: "release-bot".to_owned(),
        }),
        mode: BypassMode::Always,
    }
}

fn nightly() -> Gap {
    Gap::PublishingBranchOutside {
        branch: "nightly".to_owned(),
    }
}

/// The test-only seed writes what an accept would, so another crate's test reads it back.
#[test]
fn a_seeded_file_reads_as_the_acceptances_it_names() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    let seeded = vec![Accepted {
        gap: bot(),
        at: at("2026-12-10T10:00:00Z"),
    }];
    store.seed(&api(), API, seeded.clone()).unwrap();
    assert_eq!(store.read(&api(), API).unwrap(), seeded);
    assert_eq!(store.read(&api(), API + 1).unwrap(), []);
}

#[test]
fn a_repo_with_no_accept_has_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(Acceptances::at(tmp.path()).read(&api(), API).unwrap(), []);
}

#[test]
fn an_accepted_gap_is_read_back_with_when_it_was_accepted() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store
        .accept(&api(), API, &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    assert_eq!(
        Acceptances::at(tmp.path()).read(&api(), API).unwrap(),
        [Accepted {
            gap: bot(),
            at: at("2026-12-10T12:00:00Z"),
        }]
    );
    assert_eq!(store.gaps(&api(), API).unwrap(), [bot()]);
}

#[test]
fn a_gap_accepted_again_keeps_its_first_time_and_another_is_added() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store
        .accept(&api(), API, &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    store
        .accept(&api(), API, &[bot(), nightly()], at("2026-12-11T09:00:00Z"))
        .unwrap();
    assert_eq!(
        store.read(&api(), API).unwrap(),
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
        .accept(&api(), API, &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    assert_eq!(store.read(&web, API).unwrap(), []);

    // Another place's file under this place's name is no acceptance of this place.
    store
        .accept(&web, API, &[nightly()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    std::fs::rename(store.file_of(&web), store.file_of(&api())).unwrap();
    assert_eq!(store.read(&api(), API).unwrap(), []);
}

#[test]
fn a_gap_withdrawn_alone_reads_open_again_and_the_others_stay() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store
        .accept(&api(), API, &[bot(), nightly()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    store.withdraw_gap(&api(), API, &bot()).unwrap();
    assert_eq!(store.gaps(&api(), API).unwrap(), [nightly()]);
    // The last one withdrawn leaves no file behind.
    store.withdraw_gap(&api(), API, &nightly()).unwrap();
    assert!(!store.file_of(&api()).exists());
    // A gap never accepted, or a store with no file, is nothing to withdraw.
    store.withdraw_gap(&api(), API, &bot()).unwrap();
}

/// **Withdraw all** (#9507): every acceptance kept for the place goes, whether or not the lock
/// still reads its gap, and so does the file.
#[test]
fn withdrawing_all_leaves_no_acceptance_and_no_file() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    // A store with no file has nothing to withdraw.
    store.withdraw_all(&api()).unwrap();
    store
        .accept(&api(), API, &[bot(), nightly()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    store.withdraw_all(&api()).unwrap();
    assert_eq!(store.read(&api(), API).unwrap(), []);
    assert!(!store.file_of(&api()).exists());
}

#[test]
fn withdrawing_all_over_a_newer_versions_file_is_refused_and_leaves_it_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    written_then(&store, |file| file["v"] = serde_json::json!(V + 1));
    let before = std::fs::read(store.file_of(&api())).unwrap();
    assert!(store.withdraw_all(&api()).is_err());
    assert_eq!(std::fs::read(store.file_of(&api())).unwrap(), before);
}

#[test]
fn a_withdrawal_over_a_newer_versions_file_is_refused_and_leaves_it_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    written_then(&store, |file| file["v"] = serde_json::json!(V + 1));
    let before = std::fs::read(store.file_of(&api())).unwrap();
    assert!(store.withdraw_gap(&api(), API, &bot()).is_err());
    assert_eq!(std::fs::read(store.file_of(&api())).unwrap(), before);
}

/// What the store is for: the gaps it holds are the ones [`crate::forge::lock::read`] takes, so
/// a repo whose every open gap the person accepted reads locked except them.
#[test]
fn the_gaps_held_turn_a_repo_not_locked_into_locked_except() {
    use crate::forge::lock::{Enforcement, Facts, Protection, RefRules, Ruleset, SignIn};
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    let facts = Facts {
        repo: "acme/api".to_owned(),
        who_acts: SignIn {
            login: "the-person".to_owned(),
            id: 1,
        },
        passing: false,
        read: Ok(Protection {
            repo_id: API,
            default_branch: "main".to_owned(),
            publishing_branches: vec![],
            rulesets: vec![
                Ruleset {
                    id: RulesetId::Id(1),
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
                    id: RulesetId::Id(2),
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
            checks_bypassed: Vec::new(),
            checks_bypass_unsaid: Vec::new(),
            ci: None,
            roles_only: false,
            unread_group_rules: None,
            nested_tags_unconfirmed: false,
        }),
    };
    let LockState::NotLocked { open, .. } =
        crate::forge::lock::read(&facts, &store.gaps(&api(), API).unwrap()).state
    else {
        panic!("a disabled tag ruleset leaves the tags open");
    };
    let Ok(protection) = &facts.read else {
        unreachable!()
    };
    assert!(open.contains(&Gap::NotEnforced {
        ruleset: protection.rulesets[1].named(),
        enforcement: Enforcement::Disabled,
        uncovered: ProtectedRef::Tags,
    }));

    store
        .accept(&api(), API, &open, at("2026-12-10T12:00:00Z"))
        .unwrap();
    assert!(matches!(
        crate::forge::lock::read(&facts, &store.gaps(&api(), API).unwrap()).state,
        LockState::LockedExcept { .. }
    ));
}

/// `place`'s file in `store`, holding [`bot`] as accepted, with `change` made to its JSON.
fn written_then(store: &Acceptances, change: impl FnOnce(&mut serde_json::Value)) {
    store
        .accept(&api(), API, &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    let file = store.file_of(&api());
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    change(&mut json);
    std::fs::write(&file, serde_json::to_vec(&json).unwrap()).unwrap();
}

#[test]
fn a_file_of_a_newer_version_reads_as_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    written_then(&store, |json| json["v"] = (V + 1).into());
    assert_eq!(store.read(&api(), API).unwrap(), []);
}

#[test]
fn a_file_that_is_not_json_reads_as_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    written_then(&store, |_| {});
    std::fs::write(store.file_of(&api()), "not json").unwrap();
    assert_eq!(store.read(&api(), API).unwrap(), []);
}

#[test]
fn a_file_past_the_stores_size_reads_as_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    // A file this store wrote in every other way, padded past the size.
    written_then(&store, |json| {
        json["pad"] = "x".repeat(stored::MOST_BYTES).into();
    });
    assert_eq!(store.read(&api(), API).unwrap(), []);
}

#[cfg(unix)]
#[test]
fn a_link_where_the_file_should_be_reads_as_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let real = Acceptances::at(elsewhere.path());
    real.accept(&api(), API, &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    let store = Acceptances::at(tmp.path());
    std::os::unix::fs::symlink(real.file_of(&api()), store.file_of(&api())).unwrap();
    assert_eq!(store.read(&api(), API).unwrap(), []);
}

/// A file the system will not let purlis read is an error, not an empty store: the caller reads
/// it as no acceptance, and an accept does not write over what it could not read.
#[cfg(unix)]
#[test]
fn a_file_purlis_may_not_read_is_an_error_and_an_accept_leaves_it() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    written_then(&store, |_| {});
    let file = store.file_of(&api());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&file).is_ok() {
        // Run as root, which no mode refuses: nothing here to see.
        return;
    }
    assert!(store.read(&api(), API).is_err());
    assert!(
        store
            .accept(&api(), API, &[nightly()], at("2026-12-11T09:00:00Z"))
            .is_err()
    );
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(store.gaps(&api(), API).unwrap(), [bot()]);
}

#[cfg(unix)]
#[test]
fn the_acceptances_file_is_readable_by_its_user_alone() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store
        .accept(&api(), API, &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    let mode = std::fs::metadata(store.file_of(&api()))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
}

#[test]
fn an_accept_over_a_newer_versions_file_is_refused_and_leaves_it_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    written_then(&store, |json| json["v"] = (V + 1).into());
    let before = std::fs::read(store.file_of(&api())).unwrap();
    let refused = store
        .accept(&api(), API, &[nightly()], at("2026-12-11T09:00:00Z"))
        .unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::InvalidData, "{refused}");
    assert_eq!(std::fs::read(store.file_of(&api())).unwrap(), before);
}

/// #9434 e: a repo deleted and made again at the same path, or a path another repo takes after a
/// transfer, is another repo, and starts with no acceptance; an accept for it replaces the old
/// repo's.
#[test]
fn a_repo_made_again_at_the_same_place_has_none_of_the_old_repos_acceptances() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    store
        .accept(&api(), API, &[bot()], at("2026-12-10T12:00:00Z"))
        .unwrap();
    assert_eq!(store.gaps(&api(), API + 1).unwrap(), []);

    store
        .accept(&api(), API + 1, &[nightly()], at("2026-12-11T09:00:00Z"))
        .unwrap();
    assert_eq!(store.gaps(&api(), API + 1).unwrap(), [nightly()]);
    assert_eq!(store.gaps(&api(), API).unwrap(), []);
}

/// G7's file, as it was written before #9434: a gap's ruleset by name, an app by name, and no
/// repo id. It does not parse, which reads as no acceptance, the safe side.
#[test]
fn a_file_of_the_gap_shape_before_stable_identities_reads_as_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    let old_gap = serde_json::json!({"OtherBypassActor": {
        "ruleset": "protected branches",
        "actor": {"Integration": "release-bot"},
        "mode": "Always",
    }});
    for repo_id in [None, Some(API)] {
        let mut file = serde_json::json!({
            "v": V,
            "place": api(),
            "accepted": [{"gap": old_gap, "at": "2026-12-10T12:00:00Z"}],
        });
        if let Some(id) = repo_id {
            file["repo_id"] = id.into();
        }
        std::fs::write(store.file_of(&api()), serde_json::to_vec(&file).unwrap()).unwrap();
        assert_eq!(store.read(&api(), API).unwrap(), [], "{file}");
    }
}

/// #9449: a file this store wrote in every way but its repo id is no acceptance. The repo id is
/// never defaulted: a file that does not say which repo it is for is for none.
#[test]
fn a_file_that_lacks_only_its_repo_id_reads_as_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    written_then(&store, |json| {
        json.as_object_mut().unwrap().remove("repo_id");
    });
    assert_eq!(store.read(&api(), API).unwrap(), []);
    assert_eq!(store.read(&api(), 0).unwrap(), []);
}

/// #9448's file (version 1): a deploy key bypass with no keys, a classic bypass with no list, a
/// user by a bare text, and covers with no default branch. Under its own version it reads as no
/// acceptance; claiming this version, its gaps do not parse, which reads the same.
#[test]
fn a_file_of_the_gap_shapes_before_9449_reads_as_no_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Acceptances::at(tmp.path());
    let ruleset = serde_json::json!({
        "id": {"Id": 101}, "level": "Repository", "target": "Branch", "name": "protected branches",
    });
    let old_gaps = [
        serde_json::json!({"OtherBypassActor": {
            "ruleset": ruleset,
            "covers": {"include": ["~DEFAULT_BRANCH"], "exclude": []},
            "actor": {"DeployKey": null},
            "mode": "Always",
        }}),
        serde_json::json!({"ClassicProtectionBypass": {
            "branch": "main",
            "actor": {"User": "user 1"},
        }}),
        // Parses under this version's shapes (a covers with no default branch is `None`), so
        // only the version keeps it from covering the gap it now reads.
        serde_json::json!({"OtherBypassActor": {
            "ruleset": ruleset,
            "covers": {"include": ["~DEFAULT_BRANCH"], "exclude": []},
            "actor": {"Integration": {"id": 15368, "name": "release-bot"}},
            "mode": "Always",
        }}),
    ];
    for v in [1, 2] {
        for gap in &old_gaps {
            if v == 2 && gap.to_string().contains("release-bot") {
                continue;
            }
            let file = serde_json::json!({
                "v": v,
                "place": api(),
                "repo_id": API,
                "accepted": [{"gap": gap, "at": "2026-12-10T12:00:00Z"}],
            });
            std::fs::write(store.file_of(&api()), serde_json::to_vec(&file).unwrap()).unwrap();
            assert_eq!(store.read(&api(), API).unwrap(), [], "{file}");
        }
    }
}

/// #9449: names are shown only, so the acceptances are listed with the names the lock reads
/// now, not the ones written when each was accepted.
#[test]
fn acceptances_are_listed_with_the_names_the_lock_reads_now() {
    let renamed = match bot() {
        Gap::OtherBypassActor {
            mut ruleset,
            covers,
            mode,
            ..
        } => {
            ruleset.name = "main and releases".to_owned();
            Gap::OtherBypassActor {
                ruleset,
                covers,
                actor: Actor::Integration(Named {
                    id: 15368,
                    name: "release-bot-2".to_owned(),
                }),
                mode,
            }
        }
        _ => unreachable!(),
    };
    let lock = crate::forge::lock::Lock {
        repo: "acme/api".to_owned(),
        who_acts: crate::forge::lock::SignIn {
            login: "the-person".to_owned(),
            id: 1,
        },
        state: LockState::LockedExcept {
            accepted: vec![renamed.clone()],
        },
        residuals: crate::forge::lock::RESIDUALS.to_vec(),
    };
    let written = vec![
        Accepted {
            gap: bot(),
            at: at("2026-12-10T12:00:00Z"),
        },
        Accepted {
            gap: nightly(),
            at: at("2026-12-11T09:00:00Z"),
        },
    ];
    let listed = named_as_now(written, &lock);
    assert_eq!(listed[0].at, at("2026-12-10T12:00:00Z"));
    let Gap::OtherBypassActor { ruleset, actor, .. } = &listed[0].gap else {
        panic!("{:?}", listed[0].gap);
    };
    assert_eq!(ruleset.name, "main and releases");
    assert!(matches!(actor, Actor::Integration(app) if app.name == "release-bot-2"));
    assert_eq!(
        listed[1].gap,
        nightly(),
        "one the lock no longer reads keeps the file's"
    );
}
