// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::clearing::Uses;
use super::*;
use crate::reposmodel::tests::assert_snapshot;
use crate::reposmodel::{
    CloneState, Counts, MergeWatchState, Proposal, ReadState, RepoFolders, RowWords, Totals,
    WorkspaceRepos,
};
use crate::settings::Source;
use crate::sweep::sweeper::{Answer, Standing};
use crate::sweep::{Because, Kept, Removal};

pub(super) const GB: f64 = 1e9;

pub(super) fn proposed() -> FolderState {
    FolderState::Finished(Removal::Proposed(Because::NotChosenYet))
}

pub(super) fn known(total: f64) -> Size {
    Size::Known {
        total,
        build_outputs: total / 2.0,
        measured_at: jiff::Timestamp::UNIX_EPOCH,
        stale: false,
    }
}

pub(super) fn a_row(branch: &str, state: FolderState, size: Size) -> FolderRow {
    FolderRow {
        id: format!("branch 3:api/{branch}"),
        kind: RowKind::Branch,
        repo: "api".to_owned(),
        piece: Some(branch.to_owned()),
        branch: Some(branch.to_owned()),
        path: None,
        title: None,
        state,
        reasons: vec![],
        size,
        untouched_since: None,
        owner: None,
        last_commit: None,
        request: None,
        ahead: None,
        behind: None,
        changed: None,
        settling: None,
        busy: None,
        words: RowWords {
            name: folder_name(None, Some(branch), None),
            ..RowWords::default()
        },
        working: None,
        stale: false,
    }
}

fn uncommitted() -> Reason {
    Reason {
        kind: ReasonKind::Uncommitted,
        in_window: "Has uncommitted changes (`a.txt`).".to_owned(),
        next_step: Some("Commit or discard them.".to_owned()),
        act: None,
    }
}

fn dirty(branch: &str) -> FolderRow {
    FolderRow {
        reasons: vec![uncommitted()],
        ..a_row(branch, FolderState::Unfinished, known(GB))
    }
}

pub(super) fn a_model(each: Vec<(&str, Vec<FolderRow>)>) -> ReposModel {
    ReposModel {
        workspaces: each
            .into_iter()
            .map(|(ws, folders)| WorkspaceRepos {
                workspace: ws.to_owned(),
                read: ReadState::Read {
                    at: jiff::Timestamp::UNIX_EPOCH,
                },
                totals: Totals::default(),
                counts: Counts::default(),
                repos: vec![RepoFolders {
                    repo: "api".to_owned(),
                    clone: CloneState::Cloned,
                    subtotal: Totals::default(),
                    head: None,
                    folders,
                }],
                removed: vec![],
                earlier: 0,
                notices: vec![],
            })
            .collect(),
        disks: vec![],
        proposal: None,
        merge_watch: MergeWatchState::NotYet,
        generation: 0,
        view_is_mounted: false,
        set_aside_notices: vec![],
        badge: 0,
    }
}

pub(super) fn folder(ws: &str, piece: &str) -> Folder {
    Folder {
        ws: ws.to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    }
}

/// What the sweeper saw, where `ws`'s folders `pieces` each lose their branch.
fn deleting(ws: &str, pieces: &[&str]) -> Seen {
    Seen {
        fates: pieces
            .iter()
            .map(|piece| (folder(ws, piece), BranchFate::Deleted))
            .collect(),
        ..Seen::default()
    }
}

pub(super) fn ids(branches: &[&str]) -> Vec<String> {
    branches
        .iter()
        .map(|branch| format!("branch 3:api/{branch}"))
        .collect()
}

/// Nothing uses a build output: a list for Remove asks nothing of it.
const NO_USE: Uses<'static> = Uses {
    by_a_chat: &|_| None,
    unused_before: None,
};

fn remove(model: &ReposModel, seen: &Seen, branches: &[&str]) -> ConfirmList {
    let ids = ids(branches);
    ConfirmList::preview(model, seen, "alpha", ConfirmAction::Remove, &ids, &NO_USE)
        .expect("Remove is built")
}

fn going(list: &ConfirmList) -> Vec<(&str, &str)> {
    list.goes
        .iter()
        .map(|one| (one.workspace.as_str(), one.name.as_str()))
        .collect()
}

#[test]
fn a_remove_preview_lists_what_goes_and_what_stays() {
    let model = a_model(vec![
        (
            "alpha",
            vec![
                a_row("done", proposed(), known(3.0 * GB)),
                dirty("dirty"),
                a_row("not-read", FolderState::NotRead, known(GB)),
                FolderRow {
                    reasons: vec![crate::reposmodel::reasons::held("Review")],
                    ..a_row(
                        "held",
                        FolderState::Finished(Removal::Held {
                            by: "Review".to_owned(),
                        }),
                        known(GB),
                    )
                },
                a_row("not-asked", proposed(), known(GB)),
            ],
        ),
        ("beta", vec![a_row("done", proposed(), known(7.0 * GB))]),
    ]);
    let list = remove(
        &model,
        &deleting("alpha", &["done"]),
        &["done", "dirty", "not-read", "held", "went", "done"],
    );
    assert_eq!(
        list.goes,
        [Going {
            id: "branch 3:api/done".to_owned(),
            name: "Done".to_owned(),
            repo: "api".to_owned(),
            workspace: "alpha".to_owned(),
            bytes: Some(3.0 * GB),
            branch: BranchFate::Deleted,
            changed: false,
        }]
    );
    let stays: Vec<(&str, String)> = list
        .stays
        .iter()
        .map(|one| (one.name.as_str(), one.reason.sentence()))
        .collect();
    let said = |name, why: &str| (name, why.to_owned());
    assert_eq!(
        stays,
        [
            said(
                "Dirty",
                "Has uncommitted changes (`a.txt`). Commit or discard them."
            ),
            said("Not read", "Not finished."),
            said(
                "Held",
                "“Review” holds it. Close that chat, or mark the branch done."
            ),
            said("Went", "purlis no longer finds this folder."),
        ]
    );
    assert_eq!((list.bytes, list.unmeasured), (3.0 * GB, 0));
}

#[test]
fn an_action_not_built_yet_is_refused_by_name() {
    let model = a_model(vec![]);
    let refused = [
        ConfirmAction::PutAway,
        ConfirmAction::MarkDone,
        ConfirmAction::CanGo,
    ]
    .map(|action| ConfirmList::preview(&model, &Seen::default(), "alpha", action, &[], &NO_USE));
    assert_eq!(
        refused,
        [
            Err("PutAway is not available yet".to_owned()),
            Err("MarkDone is not available yet".to_owned()),
            Err("CanGo is not available yet".to_owned()),
        ]
    );
}

/// A branch whose fate nothing has read is listed as kept (R-314): never promised gone.
#[test]
fn a_branch_whose_fate_is_not_known_is_listed_as_kept() {
    let model = a_model(vec![("alpha", vec![a_row("done", proposed(), known(GB))])]);
    let list = remove(&model, &Seen::default(), &["done"]);
    assert_eq!(list.goes[0].branch, BranchFate::Kept);
}

#[test]
fn the_confirm_list_serializes_as_its_snapshot() {
    let model = a_model(vec![(
        "alpha",
        vec![
            a_row("done", proposed(), known(3.0 * GB)),
            a_row("unmeasured", proposed(), Size::NotMeasured),
            dirty("dirty"),
        ],
    )]);
    let list = remove(
        &model,
        &deleting("alpha", &["done"]),
        &["done", "unmeasured", "dirty"],
    );
    let refusal = Reason {
        kind: ReasonKind::ListChanged(ConfirmList::default()),
        in_window: String::new(),
        next_step: None,
        act: None,
    };
    let sent = serde_json::json!({ "list": list, "refusal": refusal });
    assert_snapshot("src/reposmodel/snapshots/confirm_list.json", &sent);
    // The window hands back what it was handed.
    let back: ConfirmList = serde_json::from_value(sent["list"].clone()).expect("it reads back");
    assert_eq!(back, list);
}

#[test]
fn unknown_sizes_sort_last() {
    let model = a_model(vec![(
        "alpha",
        vec![
            a_row("unmeasured", proposed(), Size::NotMeasured),
            a_row("small", proposed(), known(GB)),
            a_row("failed", proposed(), Size::Failed),
            a_row("large", proposed(), known(9.0 * GB)),
        ],
    )]);
    let list = remove(
        &model,
        &Seen::default(),
        &["unmeasured", "small", "failed", "large"],
    );
    let names: Vec<&str> = list.goes.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["Large", "Small", "Unmeasured", "Failed"]);
}

#[test]
fn an_unmeasured_summary_says_at_least() {
    let list = |bytes: f64, unmeasured: u32| ConfirmList {
        bytes,
        unmeasured,
        ..ConfirmList::default()
    };
    assert_eq!(
        list(3.0 * GB, 2).back_said(),
        "at least 3 GB back · 2 not measured"
    );
    assert_eq!(
        list(3.2 * GB, 1).back_said(),
        "at least 3.2 GB back · 1 not measured"
    );
    assert_eq!(list(28.0 * GB, 0).back_said(), "28 GB back");
}

/// R-186, R-313.
#[test]
fn the_first_list_spans_every_workspace_grouped_with_the_left_behind_branches() {
    let model = a_model(vec![
        (
            "alpha",
            vec![a_row("one", proposed(), known(GB)), dirty("dirty")],
        ),
        (
            "beta",
            vec![
                a_row("two", proposed(), known(5.0 * GB)),
                FolderRow {
                    reasons: vec![crate::reposmodel::reasons::held("Review")],
                    ..a_row(
                        "held",
                        FolderState::Finished(Removal::Held {
                            by: "Review".to_owned(),
                        }),
                        known(GB),
                    )
                },
            ],
        ),
    ]);
    let seen = Seen {
        left_behind: vec![LeftBehind {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            branch: "left-by-the-tidy".to_owned(),
        }],
        ..deleting("beta", &["two"])
    };
    let list = ConfirmList::first(&model, &seen);
    assert_eq!(
        going(&list),
        [
            ("alpha", "One"),
            ("alpha", "Left by the tidy"),
            ("beta", "Two")
        ],
        "a workspace at a time, its left-behind branch with it"
    );
    assert_eq!(list.goes[1].id, "branch 3:api/left-by-the-tidy");
    let stays: Vec<&str> = list.stays.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(stays, ["Held"], "only finished folders are in it");
    assert_eq!(list.bytes, 6.0 * GB);
    assert_eq!(
        restore_said(&Limits::default()),
        "You can restore one for 30 days."
    );
    let a_day = Limits {
        keep_for: std::time::Duration::from_secs(24 * 60 * 60),
        ..Limits::default()
    };
    assert_eq!(restore_said(&a_day), "You can restore one for 1 day.");
}

/// R-191: the refusal's list marks exactly what changed.
#[test]
fn a_list_read_again_marks_only_the_rows_that_changed() {
    let before = a_model(vec![(
        "alpha",
        vec![
            a_row("same", proposed(), known(GB)),
            a_row("fate", proposed(), known(GB)),
            dirty("now-goes"),
            dirty("still-dirty"),
            a_row("now-dirty", proposed(), known(GB)),
        ],
    )]);
    let shown = remove(
        &before,
        &deleting("alpha", &["same"]),
        &["same", "fate", "now-goes", "still-dirty", "now-dirty"],
    );
    let after = a_model(vec![(
        "alpha",
        vec![
            a_row("same", proposed(), known(2.0 * GB)),
            a_row("fate", proposed(), known(GB)),
            a_row("now-goes", proposed(), known(GB)),
            dirty("still-dirty"),
            dirty("now-dirty"),
            a_row("new", proposed(), known(GB)),
        ],
    )]);
    let now = shown.again(&after, &deleting("alpha", &["same", "fate"]));
    let mut marked: Vec<(&str, bool)> = now
        .goes
        .iter()
        .map(|one| (one.name.as_str(), one.changed))
        .chain(now.stays.iter().map(|one| (one.name.as_str(), one.changed)))
        .collect();
    marked.sort_unstable();
    assert_eq!(
        marked,
        [
            ("Fate", true),
            ("Now dirty", true),
            ("Now goes", true),
            ("Same", false),
            ("Still dirty", false),
        ],
        "a folder the list never showed is not in it"
    );
}

/// R-190: the ten causes, each through the model and through doctor.
#[test]
fn each_proposal_cause_reads_its_words_and_doctor_reads_the_same() {
    let why = || "read-only file system".to_owned();
    let unwritable = "purlis could not write its own records: read-only file system.";
    let cases: Vec<(Because, &str, Option<&str>)> = vec![
        (
            Because::NotChosenYet,
            "Finished. purlis is waiting for your answer above.",
            None,
        ),
        (
            Because::Listed,
            "Finished. Listed: you are asked before it is removed.",
            None,
        ),
        (
            Because::TurnedOff { by: Source::Local },
            "Finished. Remove finished folders is off.",
            None,
        ),
        (
            Because::AnotherWindowSweeps,
            "Another purlis window removes finished folders for this project.",
            Some("Another purlis window removes finished folders for this project."),
        ),
        (
            Because::NoDataFolder,
            "purlis has no data folder on this machine, so it lists finished folders and \
             removes none by itself.",
            Some(
                "purlis has no data folder on this machine, so it lists finished folders and \
                 removes none by itself.",
            ),
        ),
        (
            Because::SettingsUnreadable,
            "purlis could not read this project's settings.",
            Some("purlis could not read this project's settings."),
        ),
        (
            Because::SettingUnsaved(why()),
            "purlis could not save this setting: read-only file system. It removes nothing by \
             itself here until the setting is saved.",
            Some(
                "purlis could not save this setting: read-only file system. It removes nothing \
                 by itself here until the setting is saved.",
            ),
        ),
        (
            Because::StateUnwritable(why()),
            unwritable,
            Some(unwritable),
        ),
        (
            Because::DiskFull,
            "The disk is too full for purlis to record a removal. Free about 1 MB, then try \
             again.",
            Some(
                "The disk is too full for purlis to record a removal. Free about 1 MB, then try \
                 again.",
            ),
        ),
        (
            Because::NewerVersion,
            "A newer purlis is managing this project's folders. Update purlis to remove folders \
             here again.",
            Some("a store's `v` is newer than this purlis knows; every sweep proposes"),
        ),
    ];
    for (because, window, doctor) in cases {
        // Another window's app, or one whose state cannot be written, runs nothing itself: how
        // it stands is the cause, over whatever a kept reading says.
        let (standing, said) = match &because {
            Because::AnotherWindowSweeps => (Standing::AnotherWindow, Because::NotChosenYet),
            Because::StateUnwritable(why) => {
                (Standing::Unwritable(why.clone()), Because::NotChosenYet)
            }
            other => (Standing::Sweeps, other.clone()),
        };
        let row = a_row(
            "done",
            FolderState::Finished(Removal::Proposed(said)),
            known(GB),
        );
        let model = a_model(vec![("alpha", vec![row])]);
        let seen = Seen {
            standing: Some(standing),
            ..Seen::default()
        };
        let read = Proposal::of(&model.workspaces, &seen)
            .expect("it proposes one")
            .because;
        assert_eq!(read, because);
        assert_eq!(read.in_window(), window, "{because:?}");
        assert_eq!(read.in_doctor().as_deref(), doctor, "{because:?}");
    }
}

#[test]
fn a_proposal_counts_what_it_proposes_and_none_is_none() {
    let nothing = a_model(vec![("alpha", vec![dirty("dirty")])]);
    assert_eq!(Proposal::of(&nothing.workspaces, &Seen::default()), None);
    let model = a_model(vec![
        (
            "alpha",
            vec![a_row("one", proposed(), known(GB)), dirty("dirty")],
        ),
        ("beta", vec![a_row("two", proposed(), known(2.0 * GB))]),
        ("gamma", vec![dirty("three")]),
    ]);
    let unasked = |why: &str| {
        Kept::Not(crate::finished::NotFinished::AheadUnasked(
            crate::finished::Unasked::NotAskedYet(why.to_owned()),
        ))
    };
    let seen = Seen {
        answers: [(
            folder("alpha", "dirty"),
            Answer {
                answer: Err(unasked("not asked")),
                at: jiff::Timestamp::UNIX_EPOCH,
                stale: false,
            },
        )]
        .into(),
        ..Seen::default()
    };
    assert_eq!(
        Proposal::of(&model.workspaces, &seen),
        Some(Proposal {
            because: Because::NotChosenYet,
            folders: 2,
            bytes: Some(3.0 * GB),
            workspaces: 2,
            branches_left_behind: 0,
            still_checking: 1,
        })
    );
}

/// An empty float sum is `-0.0`, which reads as equal to zero but is sent as `-0.0`.
#[test]
fn a_list_and_a_proposal_with_no_sizes_send_a_plain_zero() {
    let model = a_model(vec![("alpha", vec![dirty("dirty")])]);
    let list = remove(&model, &Seen::default(), &["dirty"]);
    let seen = Seen {
        left_behind: vec![LeftBehind {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            branch: "left-by-the-tidy".to_owned(),
        }],
        ..Seen::default()
    };
    let proposal = Proposal::of(&model.workspaces, &seen).expect("the branch left behind");
    let sent = |bytes: f64| serde_json::to_string(&bytes).expect("it serializes");
    assert_eq!(
        (sent(list.bytes), proposal.bytes.map(sent)),
        ("0.0".to_owned(), Some("0.0".to_owned()))
    );
}
