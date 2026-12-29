// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::lock::{
    Actor, Bypass, BypassMode, Enforcement, Level, Named, Protection, RefRules, Ruleset, RulesetId,
    SignIn, Target,
};

fn api() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

fn facts() -> Facts {
    Facts {
        repo: "acme/api".to_owned(),
        who_acts: SignIn {
            login: "the-person".to_owned(),
            id: 1,
        },
        passing: false,
        read: Ok(Protection {
            repo_id: 4242,
            default_branch: "main".to_owned(),
            publishing_branches: vec!["nightly".to_owned()],
            rulesets: vec![Ruleset {
                id: RulesetId::Id(101),
                name: "protected branches".to_owned(),
                level: Level::Organization,
                target: Target::Branch,
                enforcement: Enforcement::Active,
                rules: RefRules::ALL,
                include: vec!["~DEFAULT_BRANCH".to_owned()],
                exclude: vec!["refs/heads/nightly".to_owned()],
                bypass: Some(vec![Bypass {
                    actor: Actor::Integration(Named {
                        id: 15368,
                        name: "release-bot".to_owned(),
                    }),
                    mode: BypassMode::Exempt,
                }]),
            }],
            classic: vec![],
            sign_in_can_bypass: Some(false),
            checks_bypassed: Vec::new(),
            checks_bypass_unsaid: Vec::new(),
            ci: None,
            roles_only: false,
            unread_group_rules: None,
            nested_tags_unconfirmed: false,
        }),
    }
}

fn last_read() -> LastRead {
    LastRead {
        read_at: "2026-12-10T12:00:00Z".parse().unwrap(),
        facts: facts(),
    }
}

#[test]
fn a_lock_read_written_is_read_back_whole_with_when_it_was_read() {
    let tmp = tempfile::tempdir().unwrap();
    let written = last_read();
    LockCache::at(tmp.path()).write(&api(), &written).unwrap();
    assert_eq!(
        LockCache::at(tmp.path()).read(&api()).unwrap(),
        Some(written)
    );
}

#[test]
fn a_repo_never_read_and_a_repo_that_could_not_be_read_are_told_apart() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    assert_eq!(cache.read(&api()).unwrap(), None);

    let mut cannot = last_read();
    cannot.facts.read = Err("no admin".to_owned());
    cache.write(&api(), &cannot).unwrap();
    assert_eq!(cache.read(&api()).unwrap(), Some(cannot));
}

#[test]
fn a_later_read_replaces_the_one_held() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    cache.write(&api(), &last_read()).unwrap();
    let mut later = last_read();
    later.read_at = "2026-12-11T08:00:00Z".parse().unwrap();
    cache.write(&api(), &later).unwrap();
    assert_eq!(cache.read(&api()).unwrap(), Some(later));
}

#[test]
fn a_file_that_is_not_this_caches_for_the_place_reads_as_no_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    let web = Place::github("github.com", "acme/web").unwrap();
    // Another place's file under this place's name.
    cache.write(&web, &last_read()).unwrap();
    std::fs::rename(cache.file_of(&web), cache.file_of(&api())).unwrap();
    assert_eq!(cache.read(&api()).unwrap(), None);

    // Another version.
    let text = serde_json::json!({"v": 2, "place": api()}).to_string();
    std::fs::write(cache.file_of(&api()), text).unwrap();
    assert_eq!(cache.read(&api()).unwrap(), None);

    // Not JSON at all.
    std::fs::write(cache.file_of(&api()), "not json").unwrap();
    assert_eq!(cache.read(&api()).unwrap(), None);
}

#[test]
fn facts_of_another_repo_under_this_place_read_as_no_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    let mut web = last_read();
    web.facts.repo = "acme/web".to_owned();
    cache.write(&api(), &web).unwrap();
    assert_eq!(cache.read(&api()).unwrap(), None);
}

#[cfg(unix)]
#[test]
fn a_link_where_the_file_should_be_reads_as_no_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let real = LockCache::at(elsewhere.path());
    real.write(&api(), &last_read()).unwrap();
    let cache = LockCache::at(tmp.path());
    std::os::unix::fs::symlink(real.file_of(&api()), cache.file_of(&api())).unwrap();
    assert_eq!(cache.read(&api()).unwrap(), None);
}

#[cfg(unix)]
#[test]
fn the_cache_file_is_readable_by_its_user_alone() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    cache.write(&api(), &last_read()).unwrap();
    let mode = std::fs::metadata(cache.file_of(&api()))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}

/// **A file written before the CI route was read** (#7214): `v` 2 kept a GitLab repo's facts
/// with no `ci`, which reads as a route not read rather than one with nothing open. It reads as
/// no entry, and the next read writes it again.
#[test]
fn a_gitlab_read_cached_before_its_ci_route_was_read_reads_as_no_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    let app = Place::gitlab("gitlab.com", "acme/api").unwrap();
    let text = serde_json::json!({
        "v": 2,
        "place": app,
        "read_at": "2026-12-10T12:00:00Z",
        "facts": facts(),
    })
    .to_string();
    std::fs::write(cache.file_of(&app), text).unwrap();
    assert_eq!(cache.read(&app).unwrap(), None);
}

/// **A GitLab read at this version with no CI route** (#7214): `None` reads as a route not read,
/// a residual alone, never a gap, so a file that lost it would read open by shape. It reads as
/// no entry; a GitLab read that could not be read, and a GitHub read, which has no CI route, read
/// back as written.
#[test]
fn a_gitlab_read_with_no_ci_route_reads_as_no_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    let app = Place::gitlab("gitlab.com", "acme/api").unwrap();
    cache.write(&app, &last_read()).unwrap();
    assert_eq!(cache.read(&app).unwrap(), None);

    let mut unread = last_read();
    unread.facts.read = Err("GitLab did not answer".to_owned());
    cache.write(&app, &unread).unwrap();
    assert_eq!(cache.read(&app).unwrap(), Some(unread));

    cache.write(&api(), &last_read()).unwrap();
    assert_eq!(cache.read(&api()).unwrap(), Some(last_read()));
}

/// **A GitLab read kept at `v` 3** (#9436): it was written before a project in a group carried
/// `unread_group_rules`, so its `None` would read as a project whose group's rules were read,
/// leaving out the gap that holds the lock not locked. It reads as no entry, while the same read
/// at this version reads back as written.
#[test]
fn a_gitlab_read_cached_before_its_groups_rules_were_named_reads_as_no_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = LockCache::at(tmp.path());
    let app = Place::gitlab("gitlab.com", "acme/api").unwrap();
    let mut read = last_read();
    if let Ok(protection) = &mut read.facts.read {
        protection.ci = Some(crate::forge::lock::CiRoute {
            on: false,
            job_token_pushes: false,
            unprotected_variables: Vec::new(),
            runners: Vec::new(),
            group: None,
            protected_patterns: Vec::new(),
        });
    }
    cache.write(&app, &read).unwrap();
    assert_eq!(cache.read(&app).unwrap(), Some(read));

    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(cache.file_of(&app)).unwrap()).unwrap();
    assert_eq!(kept["v"], 5, "{kept}");
    // 4 too (#10046): written before a `*` tag rule carried `nested_tags_unconfirmed`.
    for before in [3, 4] {
        kept["v"] = before.into();
        std::fs::write(cache.file_of(&app), kept.to_string()).unwrap();
        assert_eq!(cache.read(&app).unwrap(), None, "v {before}");
    }
}
