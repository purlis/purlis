// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use jiff::Timestamp;

use super::*;
use crate::reposmodel::{
    CloneState, Counts, Disk, FolderState, MergeWatchState, ReadState, RepoFolders, RowKind,
    RowWords, Size, Totals, WorkspaceRepos, row_id,
};
use crate::sweep::{Because, Removal};

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_764_000_000 + seconds).expect("a time")
}

/// `repo`'s row of `branch`, in `state`.
fn a_row(repo: &str, branch: &str, state: FolderState) -> FolderRow {
    FolderRow {
        id: row_id(RowKind::Branch, repo, Some(branch), None).expect("an id"),
        kind: RowKind::Branch,
        repo: repo.to_owned(),
        piece: Some(format!("{branch}-0000")),
        branch: Some(branch.to_owned()),
        path: Some(format!("/plane/.worktrees/{repo}/{branch}")),
        title: None,
        state,
        reasons: vec![],
        size: Size::NotMeasured,
        untouched_since: None,
        owner: None,
        last_commit: None,
        request: None,
        ahead: None,
        behind: None,
        changed: None,
        settling: None,
        busy: None,
        words: RowWords::default(),
        working: None,
        stale: false,
    }
}

fn proposed() -> FolderState {
    FolderState::Finished(Removal::Proposed(Because::NotChosenYet))
}

/// A workspace of one repo, `api`, holding `rows`.
fn workspace(name: &str, read: ReadState, rows: Vec<FolderRow>) -> WorkspaceRepos {
    WorkspaceRepos {
        workspace: name.to_owned(),
        read,
        totals: Totals {
            folders: u32::try_from(rows.len()).expect("few"),
            ..Totals::default()
        },
        counts: Counts::default(),
        repos: vec![RepoFolders {
            repo: "api".to_owned(),
            clone: CloneState::Cloned,
            subtotal: Totals::default(),
            head: None,
            folders: rows,
        }],
        removed: vec![],
        earlier: 0,
        notices: vec![],
    }
}

fn model(workspaces: Vec<WorkspaceRepos>) -> ReposModel {
    ReposModel {
        workspaces,
        disks: vec![],
        proposal: None,
        merge_watch: MergeWatchState::NotYet,
        generation: 0,
        view_is_mounted: false,
        set_aside_notices: Vec::new(),
        badge: 0,
    }
}

fn read() -> ReadState {
    ReadState::Read { at: at(5) }
}

fn gone(workspace: &str, row: &FolderRow) -> RowGone {
    RowGone {
        workspace: workspace.to_owned(),
        id: row.id.clone(),
        removed: None,
    }
}

fn upserted(workspace: &str, row: &FolderRow) -> RowUpserted {
    RowUpserted {
        workspace: workspace.to_owned(),
        row: row.clone(),
    }
}

/// Every key anywhere in `value`.
fn keys(value: &serde_json::Value, into: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, inner) in map {
                into.push(key.clone());
                keys(inner, into);
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|item| keys(item, into)),
        _ => {}
    }
}

#[test]
fn a_row_upserted_then_gone_in_one_window_is_only_in_rows_gone() {
    // R-302: the emitter compares the model it last sent with the one now, so a key is in one
    // list, by its last state.
    let (a, b) = (
        a_row("api", "a", FolderState::Unfinished),
        a_row("api", "b", FolderState::Unfinished),
    );
    let sent = model(vec![workspace("alpha", read(), vec![a.clone(), b.clone()])]);

    // `a` changed, then went, inside one window.
    let now = model(vec![workspace("alpha", read(), vec![b.clone()])]);
    let moved = changes(Some(&sent), &now).expect("a row went");
    assert_eq!(moved.rows_upserted, vec![]);
    assert_eq!(moved.rows_gone, vec![gone("alpha", &a)]);

    // `b` went, then came back finished, inside one window.
    let b_back = a_row("api", "b", proposed());
    let now = model(vec![workspace(
        "alpha",
        read(),
        vec![a.clone(), b_back.clone()],
    )]);
    let moved = changes(Some(&sent), &now).expect("a row changed");
    assert_eq!(moved.rows_upserted, vec![upserted("alpha", &b_back)]);
    assert_eq!(moved.rows_gone, vec![]);

    // A row new since the last event and gone again inside the window: in neither list, since
    // the window never had it.
    let c = a_row("api", "c", FolderState::Unfinished);
    let came = model(vec![workspace(
        "alpha",
        read(),
        vec![a.clone(), b.clone(), c.clone()],
    )]);
    assert!(changes(Some(&sent), &came).is_some(), "c came");
    assert_eq!(
        changes(Some(&sent), &sent),
        None,
        "and went before the event"
    );

    // The head arrives whole: every count and total, the read state, and no row.
    let now = model(vec![workspace(
        "alpha",
        ReadState::Reading { done: 1, of: 2 },
        vec![b.clone()],
    )]);
    let event = changes(Some(&sent), &now)
        .expect("a row went")
        .numbered("/projects/ours".to_owned(), 7);
    assert_eq!(
        event.head,
        ReposModel {
            generation: 7,
            ..model(vec![WorkspaceRepos {
                totals: Totals {
                    folders: 1,
                    ..Totals::default()
                },
                ..workspace("alpha", ReadState::Reading { done: 1, of: 2 }, vec![])
            }])
        }
    );
    assert_eq!(
        (event.plane.as_str(), event.generation),
        ("/projects/ours", 7)
    );
    assert_eq!(event.removed_upserted, vec![]);
    assert_eq!(event.removed_gone, Vec::<String>::new());
    assert_eq!(event.acts, vec![]);

    // On the wire: `{ id, removed }` with `removed` null, and no `private` anywhere.
    let wire = serde_json::to_value(&event).expect("it serializes");
    assert_eq!(
        wire["rows_gone"],
        serde_json::json!([{ "workspace": "alpha", "id": a.id, "removed": null }])
    );
    let mut every = Vec::new();
    keys(&wire, &mut every);
    assert!(!every.iter().any(|key| key == "private"), "{every:?}");
    assert!(
        [
            "plane",
            "generation",
            "rows_upserted",
            "rows_gone",
            "removed_upserted",
            "removed_gone",
            "head",
            "acts"
        ]
        .iter()
        .all(|key| wire.get(key).is_some()),
        "{wire}"
    );
}

#[test]
fn nothing_moved_is_no_event_and_the_first_sends_every_row_in_order() {
    let (a, b) = (
        a_row("api", "a", proposed()),
        a_row("api", "b", FolderState::Unfinished),
    );
    let now = model(vec![workspace("alpha", read(), vec![a.clone(), b.clone()])]);
    assert_eq!(changes(Some(&now), &now), None, "an event says something");
    // The generation the window was told is not a change.
    let numbered = ReposModel {
        generation: 4,
        ..now.clone()
    };
    assert_eq!(changes(Some(&numbered), &now), None);

    let first = changes(None, &now).expect("the first event");
    assert_eq!(
        first.rows_upserted,
        vec![upserted("alpha", &a), upserted("alpha", &b)]
    );
    assert_eq!(first.rows_gone, vec![]);
}

#[test]
fn the_head_alone_moving_is_an_event_with_no_rows() {
    let a = a_row("api", "a", FolderState::NotRead);
    let sent = model(vec![workspace(
        "alpha",
        ReadState::Reading { done: 0, of: 1 },
        vec![a.clone()],
    )]);
    let now = model(vec![workspace("alpha", read(), vec![a])]);
    let moved = changes(Some(&sent), &now).expect("the head moved");
    assert_eq!((moved.rows_upserted, moved.rows_gone), (vec![], vec![]));
    assert_eq!(moved.head.workspaces[0].read, read());
}

#[test]
fn one_repos_row_in_two_workspaces_is_two_keys() {
    // Each workspace holds a clone of its own: `api`'s branch `a` is a row in each.
    let a = a_row("api", "a", FolderState::Unfinished);
    let sent = model(vec![
        workspace("alpha", read(), vec![a.clone()]),
        workspace("beta", read(), vec![a.clone()]),
    ]);
    let now = model(vec![
        workspace("alpha", read(), vec![a.clone()]),
        workspace("beta", read(), vec![]),
    ]);
    let moved = changes(Some(&sent), &now).expect("beta's row went");
    assert_eq!(moved.rows_gone, vec![gone("beta", &a)]);
    assert_eq!(moved.rows_upserted, vec![]);
}

/// A disk at `mount`, `free` GB free, at `pressure`.
fn a_disk(mount: &str, free: f64, pressure: Pressure) -> Disk {
    Disk {
        mount: mount.to_owned(),
        free_bytes: free * 1e9,
        size_bytes: 400e9,
        read_at: at(0),
        pressure,
        waiting_for_disk: vec![],
        hysteresis: 5e9,
        cleared: None,
    }
}

/// `alpha`, with a notice of the disk at each of `mounts`.
fn noticed(mounts: &[&str]) -> WorkspaceRepos {
    WorkspaceRepos {
        notices: mounts
            .iter()
            .map(|mount| DiskNotice {
                mount: (*mount).to_owned(),
            })
            .collect(),
        ..workspace("alpha", read(), vec![])
    }
}

const LOW: Pressure = Pressure::On { threshold: 50e9 };

#[test]
fn a_low_disk_says_what_is_free_and_the_step_its_notice_comes_back_at() {
    // #10747: the title bar's words and a dismissal's return are read from here, so the window
    // holds no limit of its own.
    let ReposGlance { pressure, .. } = glance(
        "/plane".to_owned(),
        &ReposModel {
            disks: vec![a_disk("/", 38.0, LOW)],
            ..model(vec![noticed(&["/"])])
        },
    );
    assert_eq!(
        pressure,
        [DiskPressure {
            mount: "/".to_owned(),
            pressure: LOW,
            free_bytes: 38e9,
            hysteresis: 5e9,
            named: false,
        }]
    );
}

#[test]
fn a_low_disk_is_named_only_where_more_than_one_holds_folders() {
    // #10747: "38 GB free on /data" where a person has two to tell apart. The other one having
    // room does not make it one disk.
    let named = |disks: Vec<Disk>| -> Vec<(String, bool)> {
        low_disks(&disks, [])
            .pressure
            .into_iter()
            .map(|disk| (disk.mount, disk.named))
            .collect()
    };
    assert_eq!(
        named(vec![a_disk("/", 12.0, Pressure::Floor)]),
        [("/".to_owned(), false)]
    );
    assert_eq!(
        named(vec![
            a_disk("/", 300.0, Pressure::Off),
            a_disk("/data", 38.0, LOW)
        ]),
        [("/data".to_owned(), true)]
    );
}

#[test]
fn what_a_window_asks_as_it_opens_is_what_its_glance_says() {
    // #10747: a window opened while the disk is low already hears no event until it moves, so it
    // asks; the answer and the glance are one reading.
    let model = ReposModel {
        disks: vec![
            a_disk("/", 300.0, Pressure::Off),
            a_disk("/data", 38.0, LOW),
        ],
        ..model(vec![noticed(&["/data"]), workspace("beta", read(), vec![])])
    };
    let asked = low_disks(
        &model.disks,
        model
            .workspaces
            .iter()
            .map(|ws| (ws.workspace.as_str(), ws.notices.as_slice())),
    );
    let glance = glance("/plane".to_owned(), &model);
    assert_eq!(
        asked.notices,
        [WorkspaceNotices {
            workspace: "alpha".to_owned(),
            notices: vec![DiskNotice {
                mount: "/data".to_owned()
            }],
        }],
        "a workspace with no folder on a low disk has none"
    );
    assert_eq!(
        (asked.pressure, asked.notices),
        (glance.pressure, glance.notices)
    );
}

#[test]
fn a_glance_with_every_disk_roomy_says_nothing_of_them() {
    let ReposGlance {
        pressure, notices, ..
    } = glance(
        "/plane".to_owned(),
        &ReposModel {
            disks: vec![
                a_disk("/", 300.0, Pressure::Off),
                a_disk("/data", 200.0, Pressure::Off),
            ],
            ..model(vec![noticed(&[])])
        },
    );
    assert_eq!((pressure, notices), (vec![], vec![]));
}

/// The line of `row`'s removal, its id `id`.
fn a_line(id: &str, row: &FolderRow) -> RemovedEntry {
    RemovedEntry {
        id: id.to_owned(),
        at: at(60),
        repo: row.repo.clone(),
        title: None,
        branch_name: row.branch.clone().unwrap_or_default(),
        last_commit: None,
        name: "A".to_owned(),
        why_said: "You removed it".to_owned(),
        freed: None,
        why: crate::sweep::RemovedWhy::YouRemoved,
        branch: crate::sweep::BranchFate::Kept,
        tip_moved: false,
        restore: crate::reposmodel::RemovedRestore::Can,
        set_aside: None,
        busy: None,
        row: Some(row.id.clone()),
    }
}

#[test]
fn a_row_upserted_then_removed_is_only_in_rows_gone() {
    // R-302, R-086: changed, then removed, inside one coalesced window.
    let (a, b) = (
        a_row("api", "a", FolderState::Unfinished),
        a_row("api", "b", FolderState::Unfinished),
    );
    // A removal of an earlier folder on the same branch, which the last event told of.
    let old = a_line("01OLD", &a);
    let mut sent = workspace("alpha", read(), vec![a.clone(), b.clone()]);
    sent.removed = vec![old.clone()];
    let sent = model(vec![sent]);

    let new = a_line("01NEW", &a);
    let mut now = workspace("alpha", read(), vec![]);
    now.removed = vec![new.clone(), old.clone()];
    let moved = changes(Some(&sent), &model(vec![now])).expect("both rows went");

    assert_eq!(moved.rows_upserted, vec![]);
    assert_eq!(
        moved.rows_gone,
        [
            RowGone {
                removed: Some("01NEW".to_owned()),
                ..gone("alpha", &a)
            },
            // Its folder went with no line: nothing is named for it.
            gone("alpha", &b),
        ]
    );
    assert_eq!(moved.removed_upserted, [new], "and not the one told of");
    assert_eq!(moved.removed_gone, Vec::<String>::new());
    let event = moved.numbered("/plane".to_owned(), 7);
    let mut named = Vec::new();
    keys(&serde_json::to_value(&event).expect("json"), &mut named);
    assert!(!named.iter().any(|key| key == "private" || key == "row_id"));
    assert_eq!(event.removed_upserted.len(), 1);
}

#[test]
fn a_line_no_longer_among_today_s_is_gone_and_a_changed_one_is_upserted() {
    let row = a_row("api", "a", FolderState::Unfinished);
    let (one, two) = (a_line("01ONE", &row), a_line("01TWO", &row));
    let mut before = workspace("alpha", read(), vec![]);
    before.removed = vec![two.clone(), one.clone()];
    let mut freed = two.clone();
    freed.freed = Some(28e9);
    let mut now = workspace("alpha", read(), vec![]);
    now.removed = vec![freed.clone()];
    now.earlier = 1;
    let moved = changes(Some(&model(vec![before])), &model(vec![now])).expect("lines moved");
    assert_eq!(moved.removed_upserted, [freed]);
    assert_eq!(moved.removed_gone, ["01ONE"]);
}

#[cfg(unix)]
#[test]
fn a_row_gone_by_hand_is_not_named_as_its_folder_s_clearing() {
    // R-086: its build outputs were cleared, then its folder went with no line, in one window.
    let row = a_row("api", "a", FolderState::Unfinished);
    let sent = model(vec![workspace("alpha", read(), vec![row.clone()])]);
    let cleared = crate::sweep::removed::Entry {
        id: ulid::Ulid::from_parts(1_764_000_060_000, 7),
        ts: at(60).to_string(),
        repo: row.repo.clone(),
        title: None,
        branch_name: row.branch.clone().expect("a branch"),
        piece: row.piece.clone().expect("a folder"),
        base: "main".to_owned(),
        last_commit: crate::sweep::LastCommit {
            sha: String::new(),
            subject: String::new(),
            at: String::new(),
        },
        checkout_bytes: 0,
        why: crate::sweep::RemovedWhy::BuildOutputsCleared {
            because: crate::sweep::ClearedBecause::You,
        },
        branch: crate::sweep::BranchFate::Kept,
        bytes_freed: Some(1_000_000_000),
        restored: None,
        set_aside: None,
    };
    let line = crate::reposmodel::removed::heard("alpha", &cleared, false).entry;
    let mut now = workspace("alpha", read(), vec![]);
    now.removed = vec![line.clone()];
    let moved = changes(Some(&sent), &model(vec![now])).expect("a row went");
    assert_eq!(moved.rows_gone, vec![gone("alpha", &row)]);
    assert_eq!(moved.removed_upserted, [line]);
}
