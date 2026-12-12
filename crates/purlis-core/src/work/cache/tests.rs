// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::work::{Kind, State, Tracker};

fn key(text: &str) -> TrackerKey {
    TrackerKey::parse(text).unwrap()
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn api() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

fn issue(number: u64, title: &str, updated: &str) -> Cached {
    let key = TrackerKey::github("github.com", "acme/api", number).unwrap();
    Cached {
        url: format!("https://github.com/acme/api/issues/{number}"),
        key,
        title: title.to_string(),
        state: State::Open,
        labels: Vec::new(),
        milestone: None,
        assignees: Vec::new(),
        updated_at: at(updated),
    }
}

fn titles(held: &Held) -> Vec<(&str, &str)> {
    held.items()
        .iter()
        .map(|item| (item.key.as_str(), item.title.as_str()))
        .collect()
}

#[test]
fn an_item_written_is_read_back_with_every_field_the_work_view_needs() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    let mut written = issue(12, "Port the picker", "2026-12-01T10:00:00Z");
    written.labels = vec!["bug".into(), "ui".into()];
    written.milestone = Some(CachedMilestone {
        title: "1.0".into(),
        due: crate::wallclock::day(2026, 12, 31),
    });
    written.assignees = vec!["octocat".into()];
    cache.upsert(&api(), &[written.clone()], None).unwrap();

    let held = ItemCache::at(tmp.path()).read(&api()).unwrap();
    assert_eq!(held.items(), [written.clone()]);

    let item = held.item(&written.key).expect("the tracker holds the item");
    assert_eq!(item.kind, Kind::Issue);
    assert_eq!(item.title, "Port the picker");
    assert_eq!(item.url, "https://github.com/acme/api/issues/12");
    assert_eq!(item.labels, ["bug", "ui"]);
    assert_eq!(item.assignees, ["octocat"]);
    let milestone = item.milestone.expect("its milestone");
    assert_eq!(
        (milestone.title.as_str(), milestone.due),
        ("1.0", crate::wallclock::day(2026, 12, 31))
    );
}

#[test]
fn an_upsert_replaces_the_item_with_the_same_key() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    cache
        .upsert(
            &api(),
            &[issue(12, "Port the picker", "2026-12-01T10:00:00Z")],
            None,
        )
        .unwrap();
    cache
        .upsert(
            &api(),
            &[issue(12, "Port the file picker", "2026-12-02T10:00:00Z")],
            None,
        )
        .unwrap();

    let held = cache.read(&api()).unwrap();
    assert_eq!(
        titles(&held),
        [("github:github.com/acme/api#12", "Port the file picker")]
    );
}

#[test]
fn a_closed_item_is_held_closed_after_its_update() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    let open = issue(12, "Port the picker", "2026-12-01T10:00:00Z");
    cache
        .upsert(&api(), std::slice::from_ref(&open), None)
        .unwrap();
    let mut closed = issue(12, "Port the picker", "2026-12-03T10:00:00Z");
    closed.state = State::Closed;
    cache.upsert(&api(), &[closed], None).unwrap();

    let held = cache.read(&api()).unwrap();
    assert_eq!(
        held.item(&open.key).map(|item| item.state),
        Some(State::Closed)
    );
    assert_eq!(held.items().len(), 1);
}

#[test]
fn a_repos_items_are_listed_and_no_other_repos() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    let web = Place::github("github.com", "acme/web").unwrap();
    let mut other = issue(1, "Another repo's", "2026-12-01T10:00:00Z");
    other.key = TrackerKey::github("github.com", "acme/web", 1).unwrap();
    cache.upsert(&web, &[other], None).unwrap();
    cache
        .upsert(
            &api(),
            &[
                issue(13, "Write the migration", "2026-12-01T11:00:00Z"),
                issue(12, "Port the picker", "2026-12-01T10:00:00Z"),
            ],
            None,
        )
        .unwrap();

    let held = cache.read(&api()).unwrap();
    assert_eq!(
        titles(&held),
        [
            ("github:github.com/acme/api#12", "Port the picker"),
            ("github:github.com/acme/api#13", "Write the migration"),
        ]
    );
    assert_eq!(
        held.item(&key("github:github.com/acme/web#1")),
        None,
        "another repo's item is not this repo's"
    );
}

#[test]
fn an_unknown_repo_is_empty_with_no_cursor() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path().join("never-made"));
    let held = cache.read(&api()).unwrap();
    assert!(held.items().is_empty());
    assert_eq!(held.cursor(), None);
    assert_eq!(held.item(&key("github:github.com/acme/api#12")), None);
}

#[test]
fn a_later_page_updates_one_item_and_keeps_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    cache
        .upsert(
            &api(),
            &[
                issue(11, "Draw the board", "2026-12-01T09:00:00Z"),
                issue(12, "Port the picker", "2026-12-01T10:00:00Z"),
                issue(13, "Write the migration", "2026-12-01T11:00:00Z"),
            ],
            Some("2026-12-01T11:00:00Z"),
        )
        .unwrap();
    // The next poll asks what changed since the cursor: one item.
    let mut relabelled = issue(12, "Port the picker", "2026-12-02T08:00:00Z");
    relabelled.labels = vec!["ui".into()];
    cache
        .upsert(&api(), &[relabelled.clone()], Some("2026-12-02T08:00:00Z"))
        .unwrap();

    let held = cache.read(&api()).unwrap();
    assert_eq!(
        titles(&held),
        [
            ("github:github.com/acme/api#11", "Draw the board"),
            ("github:github.com/acme/api#12", "Port the picker"),
            ("github:github.com/acme/api#13", "Write the migration"),
        ],
        "the page's one item is changed and the other two are kept"
    );
    assert_eq!(held.items()[1], relabelled);
}

#[test]
fn an_older_answer_never_overwrites_a_newer_one() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    let newer = issue(12, "Port the file picker", "2026-12-02T10:00:00Z");
    cache
        .upsert(&api(), std::slice::from_ref(&newer), None)
        .unwrap();
    cache
        .upsert(
            &api(),
            &[issue(12, "Port the picker", "2026-12-01T10:00:00Z")],
            None,
        )
        .unwrap();
    assert_eq!(cache.read(&api()).unwrap().items(), [newer]);
}

#[test]
fn a_repos_cursor_survives_a_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let web = Place::github("github.com", "acme/web").unwrap();
    {
        let cache = ItemCache::at(tmp.path());
        cache
            .upsert(
                &api(),
                &[issue(12, "Port the picker", "2026-12-01T10:00:00Z")],
                Some("2026-12-01T10:00:00Z"),
            )
            .unwrap();
        cache
            .upsert(&web, &[], Some("2026-11-30T00:00:00Z"))
            .unwrap();
        // A page that brings no cursor of its own keeps the one held.
        cache.upsert(&api(), &[], None).unwrap();
    }

    let reopened = ItemCache::at(tmp.path());
    assert_eq!(
        reopened.read(&api()).unwrap().cursor(),
        Some("2026-12-01T10:00:00Z")
    );
    assert_eq!(
        reopened.read(&web).unwrap().cursor(),
        Some("2026-11-30T00:00:00Z"),
        "each repo keeps its own"
    );
}

#[test]
fn an_item_of_another_repo_is_refused_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    let mut stray = issue(1, "Another repo's", "2026-12-01T10:00:00Z");
    stray.key = TrackerKey::github("github.com", "acme/web", 1).unwrap();
    let refused = cache.upsert(&api(), &[stray], Some("2026-12-01T10:00:00Z"));
    assert!(refused.is_err());
    assert_eq!(cache.read(&api()).unwrap().cursor(), None);
}

#[test]
fn a_full_repo_drops_its_longest_unchanged_closed_items_first() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path()).holding_at_most(3);
    let mut old_closed = issue(1, "Old and closed", "2026-01-01T00:00:00Z");
    old_closed.state = State::Closed;
    let mut new_closed = issue(2, "New and closed", "2026-12-01T00:00:00Z");
    new_closed.state = State::Closed;
    let old_open = issue(3, "Old and open", "2025-01-01T00:00:00Z");
    cache
        .upsert(&api(), &[old_closed, new_closed, old_open], None)
        .unwrap();
    cache
        .upsert(
            &api(),
            &[issue(4, "New and open", "2026-12-02T00:00:00Z")],
            None,
        )
        .unwrap();

    let held = cache.read(&api()).unwrap();
    let numbers: Vec<&str> = held.items().iter().map(|i| i.title.as_str()).collect();
    assert_eq!(numbers, ["New and closed", "Old and open", "New and open"]);
}

#[test]
fn a_file_that_is_not_the_cache_purlis_writes_reads_as_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    cache
        .upsert(
            &api(),
            &[issue(12, "Port the picker", "2026-12-01T10:00:00Z")],
            Some("2026-12-01T10:00:00Z"),
        )
        .unwrap();
    let file = cache.file_of(&api());
    for not_ours in [
        &b"not json"[..],
        br#"{"v":2,"place":"github:github.com/acme/api","items":[]}"#,
        br#"{"v":1,"place":"github:github.com/acme/web","items":[]}"#,
    ] {
        std::fs::write(&file, not_ours).unwrap();
        let held = cache.read(&api()).unwrap();
        assert!(held.items().is_empty(), "{not_ours:?}");
        assert_eq!(held.cursor(), None);
    }
}

#[test]
fn a_cached_issue_and_a_gitlab_epic_name_their_own_places() {
    assert_eq!(
        Place::of(&key("github:github.com/acme/api#12")),
        Some(api())
    );
    let epic = key("gitlab:gitlab.com/acme&3");
    assert_eq!(
        Place::of(&epic).map(|p| p.as_str().to_string()),
        Some("gitlab:gitlab.com/acme".into())
    );
    assert_eq!(Place::of(&key("todo:alpha/20261002-081200-port")), None);
}

#[test]
fn a_repos_rights_visibility_and_skipped_rows_survive_its_pages_and_a_reopen() {
    use crate::forge::backend::{About, Issues, PushProtection, Visibility};
    let tmp = tempfile::tempdir().unwrap();
    {
        let cache = ItemCache::at(tmp.path());
        cache
            .set_about(
                &api(),
                &About {
                    visibility: Visibility::Internal,
                    issues: Issues::Open,
                    push_protection: PushProtection::Unknown,
                    can_push: Some(false),
                    can_triage: Some(true),
                    uploads_need_sign_in: None,
                },
            )
            .unwrap();
        cache
            .upsert_counting(
                &api(),
                &[issue(12, "Port the picker", "2026-12-01T10:00:00Z")],
                Some("2026-12-01T10:00:00Z"),
                2,
                None,
            )
            .unwrap();
        cache.upsert_counting(&api(), &[], None, 1, None).unwrap();
    }

    let held = ItemCache::at(tmp.path()).read(&api()).unwrap();
    assert_eq!(
        held.rights(),
        Some(Rights {
            push: Some(false),
            triage: Some(true),
        }),
        "a page keeps the rights its repo's read answered"
    );
    assert_eq!(
        held.visibility(),
        Some(Visibility::Internal),
        "and who can read the repo, as the same read said: GitLab's internal is kept as such, \
         not folded into public or private"
    );
    assert_eq!(held.skipped(), 3, "each fill's skipped rows are counted");
    assert_eq!(held.cursor(), Some("2026-12-01T10:00:00Z"));
    assert_eq!(
        titles(&held),
        [("github:github.com/acme/api#12", "Port the picker")]
    );
}

/// W3b (#735): when the forge last answered for a repo is kept beside its items, through a
/// reopen, and a write that took no page from the forge (a page with no time, the rights)
/// leaves it as it was. A reader offline still has every item, and how old they are.
#[test]
fn when_the_forge_last_answered_is_kept_and_only_a_page_it_answered_moves_it() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |text: &str| -> jiff::Timestamp { text.parse().unwrap() };
    {
        let cache = ItemCache::at(tmp.path());
        assert_eq!(cache.read(&api()).unwrap().read_at(), None, "never filled");
        cache
            .upsert_counting(
                &api(),
                &[issue(12, "Port the picker", "2026-12-01T10:00:00Z")],
                Some("2026-12-01T10:00:00Z"),
                0,
                Some(at("2026-12-10T09:00:00Z")),
            )
            .unwrap();
        cache.upsert(&api(), &[], None).unwrap();
        cache.set_rights(&api(), Rights::default()).unwrap();
    }
    let held = ItemCache::at(tmp.path()).read(&api()).unwrap();
    assert_eq!(held.read_at(), Some(at("2026-12-10T09:00:00Z")));
    assert_eq!(held.items().len(), 1);
    let cache = ItemCache::at(tmp.path());
    cache
        .upsert_counting(&api(), &[], None, 0, Some(at("2026-12-10T09:05:00Z")))
        .unwrap();
    assert_eq!(
        cache.read(&api()).unwrap().read_at(),
        Some(at("2026-12-10T09:05:00Z")),
        "an empty page the forge answered is a read all the same"
    );
}

#[test]
fn a_v1_file_written_before_the_visibility_was_kept_reads_with_none() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    // As W3a's fill wrote it, before the repo's visibility was kept.
    std::fs::write(
        cache.file_of(&api()),
        br#"{"v":1,"place":"github:github.com/acme/api","cursor":"2026-12-01T10:00:00Z","rights":{"push":true,"triage":null},"skipped":2,"items":[{"key":"github:github.com/acme/api#12","title":"Port the picker","state":"open","labels":[],"milestone":null,"assignees":[],"updated_at":"2026-12-01T10:00:00Z","url":"https://github.com/acme/api/issues/12"}]}"#,
    )
    .unwrap();
    let held = cache.read(&api()).unwrap();
    assert_eq!(held.visibility(), None, "no read of the repo is kept yet");
    assert_eq!(
        titles(&held),
        [("github:github.com/acme/api#12", "Port the picker")],
        "and the rest of the file reads as before"
    );
    assert_eq!(
        held.rights(),
        Some(Rights {
            push: Some(true),
            triage: None,
        })
    );
    assert_eq!(held.skipped(), 2);
}

#[test]
fn a_visibility_word_purlis_does_not_know_reads_as_none() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    std::fs::write(
        cache.file_of(&api()),
        br#"{"v":1,"place":"github:github.com/acme/api","visibility":"everyone","items":[]}"#,
    )
    .unwrap();
    assert_eq!(cache.read(&api()).unwrap().visibility(), None);
}

#[test]
fn every_place_the_cache_holds_is_listed_and_a_stranger_file_is_not() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    assert_eq!(
        cache.every_place().unwrap(),
        [],
        "nothing before the first fill"
    );
    let web = Place::github("github.com", "acme/web").unwrap();
    cache
        .upsert_counting(&api(), &[], Some("c"), 4, None)
        .unwrap();
    cache.upsert(&web, &[], Some("d")).unwrap();
    // A file of the cache's version under a name that is not its place's hash.
    std::fs::copy(cache.file_of(&web), tmp.path().join("stranger.json")).unwrap();

    let mut every: Vec<(String, u64)> = cache
        .every_place()
        .unwrap()
        .into_iter()
        .map(|(place, held)| (place.as_str().to_string(), held.skipped()))
        .collect();
    every.sort();
    assert_eq!(
        every,
        [
            ("github:github.com/acme/api".to_string(), 4),
            ("github:github.com/acme/web".to_string(), 0),
        ]
    );
}

/// #9510: **each milestone's own counts, as the forge's milestone list said**, are kept beside
/// the repo's items, through its pages and a reopen, and the next read replaces them whole: a
/// long-running milestone's progress is the forge's, not only that of the items purlis holds.
#[test]
fn a_repos_milestone_counts_from_the_forge_survive_its_pages_and_the_next_read_replaces_them() {
    use crate::forge::backend::{MilestoneProgress, Milestones};
    let progress = |title: &str, state: &str, open: u64, closed: u64| MilestoneProgress {
        number: 1,
        title: title.to_owned(),
        description: String::new(),
        due_on: None,
        state: state.to_owned(),
        open_issues: Some(open),
        closed_issues: Some(closed),
        url: String::new(),
        updated_at: String::new(),
    };
    let tmp = tempfile::tempdir().unwrap();
    {
        let cache = ItemCache::at(tmp.path());
        cache
            .set_milestones(
                &api(),
                &Milestones {
                    listed: vec![
                        progress("1.0", "open", 4, 380),
                        progress("0.9", "closed", 0, 12),
                    ],
                    cut: false,
                },
            )
            .unwrap();
        cache
            .upsert(
                &api(),
                &[issue(12, "Port the picker", "2026-12-01T10:00:00Z")],
                Some("c1"),
            )
            .unwrap();
    }
    let held = ItemCache::at(tmp.path()).read(&api()).unwrap();
    assert_eq!(
        held.milestones(),
        [
            MilestoneCount {
                title: "1.0".to_owned(),
                open: 4,
                closed: 380,
            },
            MilestoneCount {
                title: "0.9".to_owned(),
                open: 0,
                closed: 12,
            },
        ],
        "a page keeps the counts the milestone read answered"
    );
    assert_eq!(titles(&held).len(), 1, "and the counts keep the items");

    ItemCache::at(tmp.path())
        .set_milestones(
            &api(),
            &Milestones {
                listed: vec![progress("1.0", "open", 3, 381)],
                cut: false,
            },
        )
        .unwrap();
    let held = ItemCache::at(tmp.path()).read(&api()).unwrap();
    assert_eq!(
        held.milestones(),
        [MilestoneCount {
            title: "1.0".to_owned(),
            open: 3,
            closed: 381,
        }],
        "the next read replaces them whole"
    );
    assert_eq!(held.cursor(), Some("c1"));
}

/// #9553's review: **a milestone the read listed with no counts keeps those held of it**, or has
/// none: on GitLab a closed milestone, one past the counted ones, or one whose count failed.
#[test]
fn a_milestone_listed_with_no_counts_keeps_those_held_of_it_or_has_none() {
    use crate::forge::backend::{MilestoneProgress, Milestones};
    let progress = |title: &str, counts: Option<(u64, u64)>| MilestoneProgress {
        number: 1,
        title: title.to_owned(),
        description: String::new(),
        due_on: None,
        state: "open".to_owned(),
        open_issues: counts.map(|(open, _)| open),
        closed_issues: counts.map(|(_, closed)| closed),
        url: String::new(),
        updated_at: String::new(),
    };
    let tmp = tempfile::tempdir().unwrap();
    let cache = ItemCache::at(tmp.path());
    let read = |listed| {
        cache
            .set_milestones(&api(), &Milestones { listed, cut: false })
            .unwrap();
        ItemCache::at(tmp.path()).read(&api()).unwrap()
    };
    read(vec![progress("1.0", Some((4, 380)))]);
    let held = read(vec![progress("1.0", None), progress("2.0", None)]);
    assert_eq!(
        held.milestones(),
        [MilestoneCount {
            title: "1.0".to_owned(),
            open: 4,
            closed: 380,
        }],
        "1.0 keeps what was held, and 2.0, never counted, has no count"
    );
}
