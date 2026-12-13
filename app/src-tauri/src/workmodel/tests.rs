// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use purlis_core::forge::backend::{About, Issues, PushProtection, Visibility};
use purlis_core::work::cache::CachedMilestone;
use purlis_core::work::log::{Cause, Op, append, append_alias};

use purlis_core::reposmodel::{Checks, Mergeable, NeedsRead, OpenRequest, RecordedCi};

use super::board::WorkGroup;
use super::*;

const DEVICE: &str = "01K6H0Z8Y3V1N3G4QK0A9T5B7C";
/// A chat this app has open, on `api#12`.
const PICKER_CHAT: &str = "01K6H10000AAAAAAAAAAAAAAAA";
/// A chat the link log names that this app does not have open, on `app#3`.
const GONE_CHAT: &str = "01K6H10000BBBBBBBBBBBBBBBB";
/// A chat linked to a todo that was promoted to `api#14`.
const TODO_CHAT: &str = "01K6H10000CCCCCCCCCCCCCCCC";

fn key(text: &str) -> TrackerKey {
    TrackerKey::parse(text).unwrap()
}

fn at(text: &str) -> jiff::Timestamp {
    text.parse().unwrap()
}

/// The public GitHub repo.
fn api() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

/// The private GitLab project.
fn app() -> Place {
    Place::gitlab("gitlab.example.com", "team/app").unwrap()
}

fn about(visibility: Visibility) -> About {
    About {
        visibility,
        issues: Issues::Open,
        push_protection: PushProtection::Unknown,
        can_push: Some(true),
        can_triage: Some(true),
        uploads_need_sign_in: None,
    }
}

fn item(key_text: &str, title: &str, state: State, updated: &str) -> Cached {
    Cached {
        key: key(key_text),
        title: title.to_owned(),
        state,
        labels: Vec::new(),
        milestone: None,
        assignees: Vec::new(),
        updated_at: at(updated),
        url: format!("https://example.com/{title}"),
    }
}

/// **The fixture workspace**: project `alpha` with two repos in the item cache, a public
/// GitHub one and a private GitLab one, and its link log:
///
/// - `api#12`, open, labelled and in a milestone, linked to [`PICKER_CHAT`], which is open;
/// - `api#13`, closed, which the workspace links itself;
/// - `api#14`, open, which a todo [`TODO_CHAT`] works on was promoted to;
/// - `api#15`, open, linked to nothing;
/// - `app#3`, open, linked to [`GONE_CHAT`], which this app does not have open.
struct Fixture {
    _dir: tempfile::TempDir,
    dir: PathBuf,
    root: PathBuf,
    cache: ItemCache,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let root = base.join("project");
    for ws in ["alpha", "beta"] {
        std::fs::create_dir_all(root.join("workspaces").join(ws)).unwrap();
    }
    let cache = ItemCache::at(base.join("item-cache"));
    cache.set_about(&api(), &about(Visibility::Public)).unwrap();
    let mut picker = item(
        "github:github.com/acme/api#12",
        "Port the picker",
        State::Open,
        "2026-12-01T10:00:00Z",
    );
    picker.labels = vec!["bug".to_owned()];
    picker.assignees = vec!["ana".to_owned()];
    picker.milestone = Some(CachedMilestone {
        title: "1.0".to_owned(),
        due: Some(jiff::civil::date(2026, 12, 31)),
    });
    cache
        .upsert(
            &api(),
            &[
                picker,
                item(
                    "github:github.com/acme/api#13",
                    "Drop the old theme",
                    State::Closed,
                    "2026-12-05T10:00:00Z",
                ),
                item(
                    "github:github.com/acme/api#14",
                    "Name the tabs",
                    State::Open,
                    "2026-11-20T10:00:00Z",
                ),
                item(
                    "github:github.com/acme/api#15",
                    "Sort the list",
                    State::Open,
                    "2026-11-10T10:00:00Z",
                ),
            ],
            None,
        )
        .unwrap();
    cache
        .set_about(&app(), &about(Visibility::Private))
        .unwrap();
    cache
        .upsert(
            &app(),
            &[item(
                "gitlab:gitlab.example.com/team/app#3",
                "Ship the build",
                State::Open,
                "2026-12-02T10:00:00Z",
            )],
            None,
        )
        .unwrap();

    let ts = |s: &str| at(&format!("2026-12-0{s}T09:00:00Z"));
    append(
        &root,
        "alpha",
        DEVICE,
        ts("1"),
        &Op::link_chat(key("github:github.com/acme/api#12"), PICKER_CHAT),
    )
    .unwrap();
    append(
        &root,
        "alpha",
        DEVICE,
        ts("2"),
        &Op::link_chat(key("gitlab:gitlab.example.com/team/app#3"), GONE_CHAT),
    )
    .unwrap();
    append(
        &root,
        "alpha",
        DEVICE,
        ts("3"),
        &Op::link(key("github:github.com/acme/api#13")),
    )
    .unwrap();
    let todo = key("todo:alpha/20261202-090000-name-the-tabs");
    append(
        &root,
        "alpha",
        DEVICE,
        ts("4"),
        &Op::link_chat(todo.clone(), TODO_CHAT),
    )
    .unwrap();
    append_alias(
        &root,
        "alpha",
        DEVICE,
        ts("5"),
        todo,
        key("github:github.com/acme/api#14"),
        Cause::Promoted,
    )
    .unwrap();
    Fixture {
        _dir: dir,
        dir: base,
        root,
        cache,
    }
}

fn places() -> BTreeSet<Place> {
    BTreeSet::from([api(), app()])
}

fn open_chats() -> Vec<OpenChat> {
    vec![
        OpenChat {
            session: 4,
            id: PICKER_CHAT.to_owned(),
            name: "Port the picker".to_owned(),
            branch: Some("port-the-picker".to_owned()),
            folder: None,
            live: ChatLive::default(),
        },
        OpenChat {
            session: 7,
            id: TODO_CHAT.to_owned(),
            name: "Tabs".to_owned(),
            branch: None,
            folder: None,
            live: ChatLive::default(),
        },
    ]
}

fn model_of(fixture: &Fixture) -> WorkModel {
    let (repos, links) = read(&fixture.root, &fixture.cache, &places());
    model("alpha", &repos, &links, &open_chats())
}

fn row<'a>(model: &'a WorkModel, key: &str) -> &'a WorkRow {
    model
        .rows
        .iter()
        .find(|row| row.key == key)
        .unwrap_or_else(|| panic!("{key} is a row of {:?}", keys(model)))
}

fn keys(model: &WorkModel) -> Vec<&str> {
    model.rows.iter().map(|row| row.key.as_str()).collect()
}

#[test]
fn layer_one_is_every_cached_item_of_both_repos_open_first_then_the_latest_changed() {
    let f = fixture();
    let model = model_of(&f);
    assert_eq!(
        keys(&model),
        [
            "gitlab:gitlab.example.com/team/app#3",
            "github:github.com/acme/api#12",
            "github:github.com/acme/api#14",
            "github:github.com/acme/api#15",
            "github:github.com/acme/api#13",
        ],
        "the closed item comes after every open one, though it changed last"
    );
    assert_eq!((model.open_total, model.closed_total), (4, 1));
    assert_eq!(
        row(&model, "github:github.com/acme/api#13").state,
        WorkState::Closed
    );
}

#[test]
fn each_row_carries_the_items_fields_its_forge_and_repo_and_who_can_read_the_repo() {
    let f = fixture();
    let model = model_of(&f);
    let picker = row(&model, "github:github.com/acme/api#12");
    assert_eq!(picker.title, "Port the picker");
    assert_eq!(picker.state, WorkState::Open);
    assert_eq!(picker.kind, WorkKind::Issue);
    assert_eq!(picker.forge, ForgeKind::Github);
    assert_eq!(picker.repo, "github:github.com/acme/api");
    assert_eq!(picker.visibility, Some(WorkVisibility::Public));
    assert_eq!(picker.labels, ["bug"]);
    assert_eq!(picker.assignees, ["ana"]);
    assert_eq!(
        picker.milestone,
        Some(WorkMilestone {
            title: "1.0".to_owned(),
            due: Some("2026-12-31".to_owned()),
        })
    );
    assert_eq!(picker.updated_at, "2026-12-01T10:00:00Z");
    assert_eq!(picker.url, "https://example.com/Port the picker");

    let build = row(&model, "gitlab:gitlab.example.com/team/app#3");
    assert_eq!(build.forge, ForgeKind::Gitlab);
    assert_eq!(build.repo, "gitlab:gitlab.example.com/team/app");
    assert_eq!(
        build.visibility,
        Some(WorkVisibility::Private),
        "the GitLab project is private"
    );
}

#[test]
fn a_repo_the_fill_has_not_read_says_nothing_of_who_can_read_it() {
    let f = fixture();
    let unread = Place::github("github.com", "acme/web").unwrap();
    f.cache
        .upsert(
            &unread,
            &[item(
                "github:github.com/acme/web#1",
                "Fix the footer",
                State::Open,
                "2026-12-01T10:00:00Z",
            )],
            None,
        )
        .unwrap();
    let (repos, links) = read(&f.root, &f.cache, &BTreeSet::from([unread]));
    let model = model("alpha", &repos, &links, &[]);
    assert_eq!(row(&model, "github:github.com/acme/web#1").visibility, None);
}

#[test]
fn a_repo_the_forge_never_answered_for_is_named_unread_and_a_filled_one_is_not() {
    let f = fixture();
    let never = Place::github("github.com", "acme/docs").unwrap();
    let mut places = places();
    places.insert(never.clone());
    let (repos, links) = read(&f.root, &f.cache, &places);
    let model = model("alpha", &repos, &links, &[]);
    assert_eq!(model.unread, [never.as_str()]);
}

#[test]
fn a_repo_whose_cache_file_cannot_be_read_is_named_unread_never_left_out() {
    let f = fixture();
    let broken = Place::github("github.com", "acme/docs").unwrap();
    // A folder where its file should be: there, and not readable as one.
    std::fs::create_dir_all(f.cache.file_of(&broken)).unwrap();
    assert!(f.cache.read(&broken).is_err());
    let mut places = places();
    places.insert(broken.clone());
    let (repos, links) = read(&f.root, &f.cache, &places);
    let model = model("alpha", &repos, &links, &[]);
    assert_eq!(model.unread, [broken.as_str()]);
    // The readable repos are drawn as before.
    assert_eq!(model.open_total + model.closed_total, 5);
}

#[test]
fn a_repo_the_forge_answered_with_no_items_is_read_and_empty_not_unread() {
    let f = fixture();
    let empty = Place::github("github.com", "acme/docs").unwrap();
    f.cache
        .upsert_counting(&empty, &[], None, 0, Some(at("2026-12-01T10:00:00Z")))
        .unwrap();
    let (repos, links) = read(&f.root, &f.cache, &BTreeSet::from([empty]));
    let model = model("alpha", &repos, &links, &[]);
    assert!(model.unread.is_empty(), "{:?}", model.unread);
    assert!(model.rows.is_empty());
}

#[test]
fn a_gitlab_projects_internal_visibility_is_its_own_word_not_public_or_private() {
    let f = fixture();
    f.cache
        .set_about(&app(), &about(Visibility::Internal))
        .unwrap();
    let model = model_of(&f);
    assert_eq!(
        row(&model, "gitlab:gitlab.example.com/team/app#3").visibility,
        Some(WorkVisibility::Internal)
    );
}

#[test]
fn items_changed_at_the_same_time_are_ordered_by_number_not_by_text() {
    let f = fixture();
    let same = "2026-12-08T10:00:00Z";
    f.cache
        .upsert(
            &api(),
            &[
                item(
                    "github:github.com/acme/api#100",
                    "Hundred",
                    State::Open,
                    same,
                ),
                item(
                    "github:github.com/acme/api#13",
                    "Thirteen",
                    State::Open,
                    same,
                ),
                item("github:github.com/acme/api#9", "Nine", State::Open, same),
            ],
            None,
        )
        .unwrap();
    let model = model_of(&f);
    assert_eq!(
        keys(&model)[..3],
        [
            "github:github.com/acme/api#9",
            "github:github.com/acme/api#13",
            "github:github.com/acme/api#100",
        ]
    );
}

#[test]
fn a_chat_linked_to_an_item_is_on_its_row_with_its_name_and_branch() {
    let f = fixture();
    let model = model_of(&f);
    assert_eq!(
        row(&model, "github:github.com/acme/api#12").chats,
        [WorkChat {
            id: PICKER_CHAT.to_owned(),
            name: Some("Port the picker".to_owned()),
            branch: Some("port-the-picker".to_owned()),
            open: true,
            session: Some(4),
            running: false,
            needs_you: false,
            request: None,
            ci_red: false,
        }]
    );
    assert!(
        row(&model, "github:github.com/acme/api#15")
            .chats
            .is_empty(),
        "an item no chat is linked to has none"
    );
}

#[test]
fn a_chat_linked_to_a_todo_since_promoted_is_on_the_issue_the_todo_became() {
    let f = fixture();
    let model = model_of(&f);
    let chats: Vec<&str> = row(&model, "github:github.com/acme/api#14")
        .chats
        .iter()
        .map(|chat| chat.id.as_str())
        .collect();
    assert_eq!(chats, [TODO_CHAT]);
}

#[test]
fn a_link_naming_a_chat_this_app_does_not_have_open_is_kept_on_its_row_as_not_open() {
    let f = fixture();
    let model = model_of(&f);
    assert_eq!(
        row(&model, "gitlab:gitlab.example.com/team/app#3").chats,
        [WorkChat {
            id: GONE_CHAT.to_owned(),
            name: None,
            branch: None,
            open: false,
            session: None,
            running: false,
            needs_you: false,
            request: None,
            ci_red: false,
        }]
    );
}

#[test]
fn an_item_the_workspaces_log_links_is_marked_linked_and_one_it_does_not_is_not() {
    let f = fixture();
    let model = model_of(&f);
    assert!(row(&model, "github:github.com/acme/api#13").linked);
    assert!(
        row(&model, "github:github.com/acme/api#12").linked,
        "a chat's link written in the workspace's log is the workspace's too"
    );
    assert!(!row(&model, "github:github.com/acme/api#15").linked);

    let (repos, links) = read(&f.root, &f.cache, &places());
    let beta = super::model("beta", &repos, &links, &open_chats());
    assert!(
        beta.rows.iter().all(|row| !row.linked),
        "another workspace's links are not beta's"
    );
}

#[test]
fn past_200_closed_rows_those_changed_longest_ago_are_left_out_and_the_total_counts_them() {
    let f = fixture();
    let many: Vec<Cached> = (100..300)
        .map(|n| {
            item(
                &format!("github:github.com/acme/api#{n}"),
                &format!("Old {n}"),
                State::Closed,
                // Later numbers changed later.
                &format!(
                    "2026-0{}-{:02}T10:00:00Z",
                    1 + (n - 100) / 28,
                    1 + (n - 100) % 28
                ),
            )
        })
        .collect();
    f.cache.upsert(&api(), &many, None).unwrap();
    let model = model_of(&f);
    assert_eq!(
        (model.open_total, model.closed_total),
        (4, 201),
        "the model counts every row it had"
    );
    assert_eq!(model.rows.len(), 4 + MOST_ROWS);
    let left_out: Vec<String> = (100..101)
        .map(|n| format!("github:github.com/acme/api#{n}"))
        .collect();
    for gone in &left_out {
        assert!(
            !keys(&model).contains(&gone.as_str()),
            "{gone}, among the closed items changed longest ago, is left out"
        );
    }
    assert_eq!(
        keys(&model)[..4],
        [
            "gitlab:gitlab.example.com/team/app#3",
            "github:github.com/acme/api#12",
            "github:github.com/acme/api#14",
            "github:github.com/acme/api#15",
        ],
        "every open item stays"
    );
}

/// Every file and folder under `dir`, with its size, a hash of its bytes and when it last
/// changed.
fn files_under(dir: &Path) -> BTreeMap<PathBuf, (u64, u64, std::time::SystemTime)> {
    use std::hash::{Hash, Hasher};
    let mut out = BTreeMap::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                left.push(path.clone());
            }
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            if meta.is_file() {
                std::fs::read(&path).unwrap().hash(&mut hash);
            }
            out.insert(path, (meta.len(), hash.finish(), meta.modified().unwrap()));
        }
    }
    out
}

/// #737's first box: "the board rebuilds from scratch to the same state and writes no file".
#[test]
fn building_the_model_twice_from_the_same_inputs_gives_the_same_model_and_writes_no_file() {
    let f = fixture();
    let before = files_under(&f.dir);
    let first = model_of(&f);
    let second = model_of(&f);
    assert_eq!(first, second);
    assert_eq!(
        files_under(&f.dir),
        before,
        "reading and building the model wrote, removed or touched no file"
    );
}

/// W6's toggle shows the closed list as well as the open one, so 205 open items must not starve
/// the 3 closed ones: each state is capped at [`MOST_ROWS`] on its own.
#[test]
fn past_200_open_items_the_closed_ones_are_still_in_the_model() {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let root = base.join("project");
    std::fs::create_dir_all(root.join("workspaces/alpha")).unwrap();
    let cache = ItemCache::at(base.join("item-cache"));
    let mut items: Vec<Cached> = (1..=205)
        .map(|n| {
            item(
                &format!("github:github.com/acme/api#{n}"),
                &format!("Open {n}"),
                State::Open,
                "2026-12-01T10:00:00Z",
            )
        })
        .collect();
    items.extend((1001..=1003).map(|n| {
        item(
            &format!("github:github.com/acme/api#{n}"),
            &format!("Closed {n}"),
            State::Closed,
            "2026-12-09T10:00:00Z",
        )
    }));
    cache.upsert(&api(), &items, None).unwrap();
    let (repos, links) = read(&root, &cache, &BTreeSet::from([api()]));
    let model = model("alpha", &repos, &links, &[]);
    let closed = model
        .rows
        .iter()
        .filter(|row| row.state == WorkState::Closed)
        .count();
    let open = model.rows.len() - closed;
    assert_eq!(closed, 3, "every closed item is kept beside 205 open ones");
    assert_eq!(open, MOST_ROWS, "the open items are capped on their own");
    assert_eq!(
        (model.open_total, model.closed_total),
        (205, 3),
        "each state's total, for W6's \"200 of N\""
    );
}

// **The card's live state** (W15, #739): each linked chat's running, needs you, request open
// and CI red, from what the app already holds of it. One test per state, then the model.

/// The commit a folder's branch is at, in these tests.
const TIP: &str = "1111111111111111111111111111111111111111";
/// Another commit: one the branch has moved on from.
const OLDER: &str = "2222222222222222222222222222222222222222";

/// An open request of a folder's branch, `#31`, whose own checks say `checks`.
fn request(checks: Checks) -> OpenRequest {
    OpenRequest {
        number: 31,
        mergeable: Mergeable::Clean,
        checks,
        head: Some(TIP.to_owned()),
    }
}

/// The CI the forge cache recorded for a folder: `state`, for request `#31`, about `head`.
fn recorded(state: &str, head: &str) -> RecordedCi {
    RecordedCi {
        state: Some(state.to_owned()),
        request: Some(31),
        at: at("2026-12-10T09:00:00Z"),
        head: Some(head.to_owned()),
    }
}

/// What the sweeper read of a folder at [`TIP`]: its open request and its recorded CI.
fn folder(request: Option<OpenRequest>, ci: Option<RecordedCi>) -> NeedsRead {
    NeedsRead {
        request,
        ci,
        tip: Some(TIP.to_owned()),
        ..NeedsRead::default()
    }
}

#[test]
fn a_chat_whose_turn_is_in_flight_is_running_and_nothing_else() {
    assert_eq!(
        live(true, false, None),
        ChatLive {
            running: true,
            ..ChatLive::default()
        }
    );
}

#[test]
fn a_chat_in_the_needs_you_queue_needs_you() {
    assert_eq!(
        live(false, true, None),
        ChatLive {
            needs_you: true,
            ..ChatLive::default()
        }
    );
}

#[test]
fn a_chat_whose_folder_has_an_open_request_shows_it_open_with_its_number() {
    let read = folder(Some(request(Checks::Passing)), None);
    assert_eq!(
        live(false, false, Some(&read)),
        ChatLive {
            request: Some(31),
            ..ChatLive::default()
        }
    );
}

#[test]
fn a_request_whose_checks_fail_is_ci_red() {
    let read = folder(Some(request(Checks::Failing)), None);
    let live = live(false, false, Some(&read));
    assert_eq!((live.request, live.ci_red), (Some(31), true));
}

#[test]
fn a_request_with_no_checks_of_its_own_is_ci_red_where_its_ci_failed_at_the_folders_tip() {
    let read = folder(Some(request(Checks::None)), Some(recorded("failed", TIP)));
    assert!(live(false, false, Some(&read)).ci_red);
}

#[test]
fn ci_that_failed_at_a_commit_the_branch_has_left_is_not_red() {
    let read = folder(Some(request(Checks::None)), Some(recorded("failed", OLDER)));
    let live = live(false, false, Some(&read));
    assert_eq!((live.request, live.ci_red), (Some(31), false));
}

#[test]
fn running_or_passing_checks_are_not_red() {
    for checks in [Checks::Running, Checks::Passing, Checks::None] {
        let read = folder(Some(request(checks)), None);
        assert!(!live(false, false, Some(&read)).ci_red, "{checks:?}");
    }
}

#[test]
fn a_folder_with_no_open_request_shows_none_and_its_failed_ci_at_the_tip_is_red() {
    let read = folder(
        None,
        Some(RecordedCi {
            request: None,
            ..recorded("failed", TIP)
        }),
    );
    assert_eq!(
        live(false, false, Some(&read)),
        ChatLive {
            ci_red: true,
            ..ChatLive::default()
        }
    );
}

#[test]
fn a_failed_run_of_a_request_since_closed_is_not_red() {
    // The cache recorded #31's run failing at the tip; #31 is no longer open, so the card has
    // no request badge, and "CI failing" beside none would be about a closed request.
    let read = folder(None, Some(recorded("failed", TIP)));
    assert_eq!(live(false, false, Some(&read)), ChatLive::default());
}

#[test]
fn a_chat_the_app_knows_nothing_of_shows_no_state() {
    assert_eq!(live(false, false, None), ChatLive::default());
    assert_eq!(
        live(false, false, Some(&NeedsRead::default())),
        ChatLive::default()
    );
}

#[test]
fn the_model_carries_each_open_chats_live_state_onto_its_rows_and_none_for_a_chat_not_open() {
    let f = fixture();
    let (repos, links) = read(&f.root, &f.cache, &places());
    let mut chats = open_chats();
    let read = folder(Some(request(Checks::Failing)), None);
    chats[0].live = live(true, true, Some(&read));
    let model = model("alpha", &repos, &links, &chats);
    let picker = &row(&model, "github:github.com/acme/api#12").chats[0];
    assert_eq!(
        (
            picker.running,
            picker.needs_you,
            picker.request,
            picker.ci_red
        ),
        (true, true, Some(31), true)
    );
    let gone = &row(&model, "gitlab:gitlab.example.com/team/app#3").chats[0];
    assert_eq!(
        (gone.running, gone.needs_you, gone.request, gone.ci_red),
        (false, false, None, false)
    );
}

#[test]
fn a_chats_folder_is_the_listed_folder_its_directory_is_in() {
    let listed = |piece: &str, path: &str| purlis_core::sweep::ListedFolder {
        folder: purlis_core::sweep::Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        },
        branch: Some(piece.to_owned()),
        path: PathBuf::from(path),
        gone: false,
        last_commit: None,
        borrows_objects: false,
    };
    let folders = [
        listed("one", "/p/workspaces/alpha/.worktrees/api/one"),
        listed("one-more", "/p/workspaces/alpha/.worktrees/api/one-more"),
    ];
    let found = |cwd: &str| {
        folder_of(Path::new(cwd), folders.iter()).map(|listed| listed.folder.piece.clone())
    };
    assert_eq!(
        found("/p/workspaces/alpha/.worktrees/api/one-more"),
        Some("one-more".to_owned())
    );
    assert_eq!(
        found("/p/workspaces/alpha/.worktrees/api/one/src"),
        Some("one".to_owned())
    );
    assert_eq!(found("/p/workspaces/alpha/api"), None);
}

// W12 (#738): what the detail pane offers, from the rights the fill read.

/// The rights `push` and `triage`, as a repo read answers them.
fn rights(push: Option<bool>, triage: Option<bool>) -> Rights {
    Rights { push, triage }
}

const EVERYTHING: WorkMay = WorkMay {
    body: true,
    labels: true,
    milestone: true,
};

#[test]
fn a_repo_the_person_may_push_to_offers_every_control_of_its_issues() {
    let f = fixture();
    let model = model_of(&f);
    assert_eq!(row(&model, "github:github.com/acme/api#12").may, EVERYTHING);
    assert_eq!(
        row(&model, "gitlab:gitlab.example.com/team/app#3").may,
        EVERYTHING
    );
}

#[test]
fn a_user_without_triage_rights_is_offered_no_label_control_on_either_forge() {
    let f = fixture();
    for place in [api(), app()] {
        f.cache
            .set_rights(&place, rights(Some(false), Some(false)))
            .unwrap();
    }
    let model = model_of(&f);
    for key in [
        "github:github.com/acme/api#12",
        "gitlab:gitlab.example.com/team/app#3",
    ] {
        assert_eq!(row(&model, key).may, WorkMay::default(), "{key}");
    }
}

#[test]
fn rights_the_fill_has_not_read_offer_nothing() {
    let f = fixture();
    let unread = Place::github("github.com", "acme/unread").unwrap();
    f.cache
        .upsert(
            &unread,
            &[item(
                "github:github.com/acme/unread#1",
                "Read me",
                State::Open,
                "2026-12-03T10:00:00Z",
            )],
            None,
        )
        .unwrap();
    let (repos, links) = read(&f.root, &f.cache, &BTreeSet::from([unread]));
    let model = model("alpha", &repos, &links, &open_chats());
    assert_eq!(
        row(&model, "github:github.com/acme/unread#1").may,
        WorkMay::default()
    );
}

#[test]
fn triage_alone_offers_labels_and_milestone_and_on_github_not_the_description() {
    let triage = Some(rights(Some(false), Some(true)));
    assert_eq!(
        may(triage, ForgeKind::Github, WorkKind::Issue),
        WorkMay {
            body: false,
            labels: true,
            milestone: true,
        }
    );
    // A GitLab Reporter edits an issue's description.
    assert_eq!(may(triage, ForgeKind::Gitlab, WorkKind::Issue), EVERYTHING);
}

#[test]
fn rights_a_forge_did_not_say_are_none_and_push_carries_triage() {
    let unsaid = Some(rights(None, None));
    for forge in [ForgeKind::Github, ForgeKind::Gitlab] {
        assert_eq!(may(unsaid, forge, WorkKind::Issue), WorkMay::default());
        assert_eq!(
            may(Some(rights(Some(true), None)), forge, WorkKind::Issue),
            EVERYTHING
        );
    }
}

#[test]
fn an_epic_offers_no_control_whatever_the_rights() {
    let all = Some(rights(Some(true), Some(true)));
    assert_eq!(
        may(all, ForgeKind::Gitlab, WorkKind::Epic),
        WorkMay::default()
    );
}

// **Group by one field** (W7, #737): the board and the milestones view, from one mechanism.

/// An item of `key_text` in the milestone `title`, due on `due` where it has a due day.
fn in_milestone(
    key_text: &str,
    state: State,
    updated: &str,
    title: &str,
    due: Option<jiff::civil::Date>,
) -> Cached {
    let mut it = item(key_text, key_text, state, updated);
    it.milestone = Some(CachedMilestone {
        title: title.to_owned(),
        due,
    });
    it
}

/// The fixture, with `1.0` given two closed items (one in each repo) beside `api#12`, and an
/// earlier milestone `0.9` holding one open item.
fn grouped_fixture() -> Fixture {
    let f = fixture();
    let due = Some(jiff::civil::date(2026, 12, 31));
    f.cache
        .upsert(
            &api(),
            &[
                in_milestone(
                    "github:github.com/acme/api#16",
                    State::Closed,
                    "2026-12-06T10:00:00Z",
                    "1.0",
                    due,
                ),
                in_milestone(
                    "github:github.com/acme/api#17",
                    State::Open,
                    "2026-11-01T10:00:00Z",
                    "0.9",
                    Some(jiff::civil::date(2026, 11, 30)),
                ),
            ],
            None,
        )
        .unwrap();
    f.cache
        .upsert(
            &app(),
            &[in_milestone(
                "gitlab:gitlab.example.com/team/app#4",
                State::Closed,
                "2026-12-03T10:00:00Z",
                "1.0",
                due,
            )],
            None,
        )
        .unwrap();
    f
}

/// A group as `(key, title, due, closed, total, rows)`.
type Said<'a> = (&'a str, &'a str, Option<&'a str>, u32, u32, Vec<&'a str>);

/// Each group as [`Said`].
fn said(groups: &[WorkGroup]) -> Vec<Said<'_>> {
    groups
        .iter()
        .map(|group| {
            (
                group.key.as_str(),
                group.title.as_str(),
                group.due.as_deref(),
                group.closed,
                group.total,
                group.rows.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

/// #737's acceptance, for W7: "the board rebuilds to the same state and writes no file". The
/// board (by state) and the milestones (with their progress) are built twice from the same cache
/// and come out the same, and building them wrote nothing.
#[test]
fn the_board_rebuilds_to_the_same_state_and_writes_no_file() {
    let f = grouped_fixture();
    let before = files_under(&f.dir);
    let first = model_of(&f);
    let second = model_of(&f);
    assert_eq!(
        first.groups, second.groups,
        "the same cache, the same groups"
    );
    assert_eq!(
        files_under(&f.dir),
        before,
        "grouping wrote, removed or touched no file"
    );
    let api = |n: u32| format!("github:github.com/acme/api#{n}");
    let (a12, a13, a14, a15, a16, a17) = (api(12), api(13), api(14), api(15), api(16), api(17));
    let g3 = "gitlab:gitlab.example.com/team/app#3";
    let g4 = "gitlab:gitlab.example.com/team/app#4";
    assert_eq!(
        said(&first.groups.state),
        vec![
            (
                "open",
                "Open",
                None,
                0,
                5,
                vec![g3, a12.as_str(), a14.as_str(), a15.as_str(), a17.as_str()]
            ),
            (
                "closed",
                "Closed",
                None,
                3,
                3,
                vec![a16.as_str(), a13.as_str(), g4]
            ),
        ],
        "the board: Open then Closed, each in the model's order"
    );
    assert_eq!(
        said(&first.groups.milestone),
        vec![
            (
                "milestone:0.9",
                "0.9",
                Some("2026-11-30"),
                0,
                1,
                vec![a17.as_str()]
            ),
            (
                "milestone:1.0",
                "1.0",
                Some("2026-12-31"),
                2,
                3,
                vec![a12.as_str(), a16.as_str(), g4]
            ),
            (
                "none",
                "No milestone",
                None,
                1,
                4,
                vec![g3, a14.as_str(), a15.as_str(), a13.as_str()]
            ),
        ],
        "a group per milestone across both repos, the soonest due first, with its closed of all"
    );
}

/// A milestone's progress counts every item of it, not only the rows W6's cap leaves: 205 closed
/// items and 1 open one are 205 of 206, though only 200 closed rows are drawn.
#[test]
fn a_milestones_progress_counts_the_items_the_cap_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let root = base.join("project");
    std::fs::create_dir_all(root.join("workspaces/alpha")).unwrap();
    let cache = ItemCache::at(base.join("item-cache"));
    let mut items: Vec<Cached> = (1..=205)
        .map(|n| {
            in_milestone(
                &format!("github:github.com/acme/api#{n}"),
                State::Closed,
                "2026-12-01T10:00:00Z",
                "1.0",
                None,
            )
        })
        .collect();
    items.push(in_milestone(
        "github:github.com/acme/api#999",
        State::Open,
        "2026-12-01T10:00:00Z",
        "1.0",
        None,
    ));
    cache.upsert(&api(), &items, None).unwrap();
    let (repos, links) = read(&root, &cache, &BTreeSet::from([api()]));
    let model = model("alpha", &repos, &links, &[]);
    let [milestone] = model.groups.milestone.as_slice() else {
        panic!("one milestone: {:?}", said(&model.groups.milestone));
    };
    assert_eq!((milestone.closed, milestone.total), (205, 206));
    assert_eq!(
        milestone.rows.len(),
        1 + MOST_ROWS,
        "its rows are the model's"
    );
    assert_eq!(milestone.due, None, "a milestone with no due day says none");
}

/// The counts the forge's milestone list said, as the fill keeps them.
fn milestone_counts(listed: &[(&str, u64, u64)]) -> purlis_core::forge::backend::Milestones {
    purlis_core::forge::backend::Milestones {
        listed: listed
            .iter()
            .map(
                |(title, open, closed)| purlis_core::forge::backend::MilestoneProgress {
                    number: 1,
                    title: (*title).to_owned(),
                    description: String::new(),
                    due_on: None,
                    state: "open".to_owned(),
                    open_issues: Some(*open),
                    closed_issues: Some(*closed),
                    url: String::new(),
                    updated_at: String::new(),
                },
            )
            .collect(),
        cut: false,
    }
}

/// #9510: **a milestone's progress is the forge's own count** where its repo's milestone list
/// named it, those items purlis does not hold included, and the items purlis holds in a repo
/// whose list did not: `1.0` is 2 open and 40 closed on `api`, and holds one closed item on
/// `app`, so 41 of 43, though purlis holds 3 of its items. It names both repos it spans.
#[test]
fn a_milestones_progress_is_the_forges_own_count_and_it_names_the_repos_it_spans() {
    let f = grouped_fixture();
    f.cache
        .set_milestones(&api(), &milestone_counts(&[("1.0", 2, 40), ("0.9", 1, 0)]))
        .unwrap();
    let model = model_of(&f);
    let one = model
        .groups
        .milestone
        .iter()
        .find(|group| group.key == "milestone:1.0")
        .unwrap();
    assert_eq!(
        (one.closed, one.total, one.held),
        (41, 43, 3),
        "the forge's counts on api, the items held on app"
    );
    assert_eq!(
        one.repos,
        [
            "github:github.com/acme/api",
            "gitlab:gitlab.example.com/team/app"
        ],
        "a title shared across repos names each"
    );
    let groups = &model.groups.milestone;
    let none = groups.iter().find(|group| group.key == "none").unwrap();
    assert!(none.repos.is_empty(), "no milestone spans no repo");
    assert!(
        model
            .groups
            .state
            .iter()
            .all(|group| group.repos.is_empty()),
        "nor does a state"
    );
    let open = model.groups.state.iter().find(|g| g.key == "open").unwrap();
    assert_eq!(
        (open.total, open.held),
        (5, 5),
        "a state counts the items purlis holds"
    );
}

/// #9510: **milestones with open items come first**: a finished milestone due before them (`0.8`,
/// every item closed) no longer sits above the current one, but after every open one; and one the
/// forge counts as finished goes with it, whatever purlis holds.
#[test]
fn milestones_with_open_items_come_before_the_finished_ones() {
    let f = grouped_fixture();
    f.cache
        .upsert(
            &api(),
            &[
                in_milestone(
                    "github:github.com/acme/api#18",
                    State::Closed,
                    "2026-10-01T10:00:00Z",
                    "0.8",
                    Some(jiff::civil::date(2026, 10, 31)),
                ),
                in_milestone(
                    "github:github.com/acme/api#19",
                    State::Open,
                    "2026-10-01T10:00:00Z",
                    "0.7",
                    Some(jiff::civil::date(2026, 9, 30)),
                ),
                in_milestone(
                    "github:github.com/acme/api#20",
                    State::Closed,
                    "2026-10-01T10:00:00Z",
                    "later",
                    None,
                ),
            ],
            None,
        )
        .unwrap();
    // The forge says 0.7's one open item has since closed.
    f.cache
        .set_milestones(&api(), &milestone_counts(&[("0.7", 0, 1)]))
        .unwrap();
    let model = model_of(&f);
    let order: Vec<&str> = model
        .groups
        .milestone
        .iter()
        .map(|group| group.title.as_str())
        .collect();
    assert_eq!(
        order,
        ["0.9", "1.0", "0.7", "0.8", "later", "No milestone"],
        "open ones by due day, then finished ones by due day, then no milestone"
    );
}

/// With no item cache on this machine there is nothing to group, but the board still has its two
/// columns, so the view never draws a board with none.
#[test]
fn with_no_item_cache_the_board_has_its_two_empty_columns_and_no_milestone() {
    let f = fixture();
    let model = answer(&f.root, "alpha", None, &[]).unwrap();
    assert_eq!(
        said(&model.groups.state),
        vec![
            ("open", "Open", None, 0, 0, vec![]),
            ("closed", "Closed", None, 0, 0, vec![]),
        ]
    );
    assert!(model.groups.milestone.is_empty());
}

// **The card's live state on GitLab** (W17a, #740): the same four states, read from the same
// sources, for a chat on a GitLab issue: its merge request by its iid, and its pipeline red
// where GitLab's pipeline status, as the forge cache records it, failed.

/// An open merge request of a folder's branch, `!7`, whose own checks say `checks`.
fn merge_request(checks: Checks) -> OpenRequest {
    OpenRequest {
        number: 7,
        ..request(checks)
    }
}

/// The GitLab row `app#3`, with [`GONE_CHAT`] open in this app on its branch, in state `live`.
fn gitlab_card(live: ChatLive) -> WorkChat {
    let f = fixture();
    let (repos, links) = read(&f.root, &f.cache, &places());
    let chats = [OpenChat {
        session: 9,
        id: GONE_CHAT.to_owned(),
        name: "Ship the build".to_owned(),
        branch: Some("3-ship-the-build".to_owned()),
        folder: None,
        live,
    }];
    let model = model("alpha", &repos, &links, &chats);
    let row = row(&model, "gitlab:gitlab.example.com/team/app#3");
    assert_eq!(row.forge, ForgeKind::Gitlab);
    assert_eq!(row.chats.len(), 1, "{row:?}");
    row.chats[0].clone()
}

/// A card's four states: running, needs you, its request, its CI red.
fn states(card: &WorkChat) -> (bool, bool, Option<u64>, bool) {
    (card.running, card.needs_you, card.request, card.ci_red)
}

#[test]
fn on_gitlab_a_chat_whose_turn_is_in_flight_is_running() {
    let card = gitlab_card(live(true, false, None));
    assert_eq!(states(&card), (true, false, None, false));
}

#[test]
fn on_gitlab_a_chat_in_the_needs_you_queue_needs_you() {
    let card = gitlab_card(live(false, true, None));
    assert_eq!(states(&card), (false, true, None, false));
}

#[test]
fn on_gitlab_a_chat_whose_branch_has_an_open_merge_request_shows_it_by_its_iid() {
    let read = folder(Some(merge_request(Checks::Passing)), None);
    let card = gitlab_card(live(false, false, Some(&read)));
    assert_eq!(states(&card), (false, false, Some(7), false));
}

#[test]
fn on_gitlab_a_merge_request_whose_pipeline_failed_at_the_tip_is_red() {
    let ci = RecordedCi {
        request: Some(7),
        ..recorded("failed", TIP)
    };
    let read = folder(Some(merge_request(Checks::None)), Some(ci));
    let card = gitlab_card(live(true, false, Some(&read)));
    assert_eq!(states(&card), (true, false, Some(7), true));
}

#[test]
fn on_gitlab_a_failed_pipeline_at_the_tip_with_no_merge_request_is_red() {
    let ci = RecordedCi {
        request: None,
        ..recorded("failed", TIP)
    };
    let read = folder(None, Some(ci));
    let card = gitlab_card(live(false, false, Some(&read)));
    assert_eq!(states(&card), (false, false, None, true));
}

#[test]
fn on_gitlab_a_pipeline_that_failed_at_a_commit_the_branch_has_left_is_not_red() {
    let ci = RecordedCi {
        request: Some(7),
        ..recorded("failed", OLDER)
    };
    let read = folder(Some(merge_request(Checks::None)), Some(ci));
    let card = gitlab_card(live(false, false, Some(&read)));
    assert_eq!(states(&card), (false, false, Some(7), false));
}

/// A GitLab whose pipelines list answers one pipeline, `status` at [`TIP`].
struct Pipelines(&'static str);

impl purlis_core::forge::transport::Transport for Pipelines {
    fn send(
        &self,
        _forge: &purlis_core::forge::Forge,
        _call: &purlis_core::forge::transport::Call,
    ) -> Result<purlis_core::forge::transport::Reply, purlis_core::forge::transport::NoAnswer> {
        let out = serde_json::json!([{"id": 1, "status": self.0, "sha": TIP}]).to_string();
        Ok(purlis_core::forge::transport::Reply::of(
            0,
            out,
            String::new(),
        ))
    }

    fn check_auth(
        &self,
        _forge: &purlis_core::forge::Forge,
    ) -> Result<(), purlis_core::forge::ForgeError> {
        Ok(())
    }
}

#[test]
fn on_gitlab_only_a_failed_pipeline_is_red_of_every_status_gitlab_names() {
    // GitLab 19.4's thirteen pipeline statuses (`doc/api/pipelines.md`), read by the GitLab
    // backend's `ci_at` as the forge cache's refresh reads them, then by the card.
    let statuses = [
        "created",
        "waiting_for_resource",
        "preparing",
        "waiting_for_callback",
        "pending",
        "running",
        "success",
        "failed",
        "canceling",
        "canceled",
        "skipped",
        "manual",
        "scheduled",
    ];
    for status in statuses {
        let backend = purlis_core::forge::Forge {
            kind: purlis_core::forge::Kind::GitLab,
            host: "gitlab.example.com".into(),
        }
        .backend_over(std::sync::Arc::new(Pipelines(status)));
        let ci = backend
            .ci_at(
                &purlis_core::forge::backend::Caller::window().background(),
                "team/app",
                "3-ship-the-build",
            )
            .unwrap_or_else(|_| panic!("{status}: the pipeline is read"));
        assert_eq!(ci.at.as_deref(), Some(TIP), "{status}");
        let recorded = RecordedCi {
            state: ci.word.clone(),
            request: Some(7),
            at: at("2026-12-10T09:00:00Z"),
            head: ci.at,
        };
        let read = folder(Some(merge_request(Checks::None)), Some(recorded));
        assert_eq!(
            live(false, false, Some(&read)).ci_red,
            status == "failed",
            "{status}, recorded as {:?}",
            ci.word
        );
    }
}
