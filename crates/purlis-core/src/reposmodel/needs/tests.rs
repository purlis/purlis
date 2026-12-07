// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! M2 (#8168): what needs the person, from each of its sources and in urgency order, and the
//! one badge count (R-287, R-288, R-293, R-120's badge half, R-286 and R-454's later parts).
//! The smoke cases are the #7997 prototype's (`ReposView.prototype.smoke.test.tsx` and
//! `ReposView.prototype.model.ts` at `2a4fe37d6b`), ported.

use jiff::Timestamp;

use super::*;
use crate::reposmodel::{
    Checks, CloneState, Counts, FolderNeedsYou, FolderRow, FolderState, ReadState, Reason,
    ReasonKind, RepoFolders, RowKind, RowWords, Size, Totals, WorkspaceRepos,
};
use crate::sweep::{Removal, SetAsideWhy};

fn at() -> Timestamp {
    "2026-12-03T15:30:00Z".parse().expect("a time")
}

fn open(number: u64, mergeable: Mergeable, checks: Checks) -> OpenRequest {
    OpenRequest {
        number,
        mergeable,
        checks,
        head: None,
    }
}

/// The commit a folder's branch is at, in the cases where its recorded CI is about it.
const TIP: &str = "1111111111111111111111111111111111111111";
/// Another commit: the one a push or a force-push left the branch at, or the local commit
/// not yet pushed.
const OTHER: &str = "2222222222222222222222222222222222222222";

fn layers(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Sources that say nothing needs the person: wired as the plane is, nothing behind.
fn quiet() -> Sources {
    Sources {
        request: None,
        ci: None,
        behind: Some(0),
        changed: Some(0),
        chat_in_it: false,
        plane_layers: layers(&["claude"]),
        folder_layers: layers(&["claude"]),
        tip: None,
    }
}

// ---------------------------------------------------------------------------------------------
// R-287.

/// **Each needs-you fact comes from its source** (R-287): a conflicting request and one passing
/// every check from the RequestCache, a failed `ci` from the forge cache's last recorded state,
/// a reading behind with changes from the sweep, and a plane layer the folder lacks.
#[test]
fn each_needs_you_fact_comes_from_its_source() {
    let conflict = Sources {
        request: Some(open(8005, Mergeable::Conflicts, Checks::Passing)),
        ..quiet()
    };
    assert_eq!(
        needs_you(&conflict),
        vec![FolderNeedsYou::Conflict { request: 8005 }]
    );

    let waiting = Sources {
        request: Some(open(8006, Mergeable::Clean, Checks::Passing)),
        ..quiet()
    };
    assert_eq!(
        needs_you(&waiting),
        vec![FolderNeedsYou::MergeWaiting { request: 8006 }]
    );

    let failed = Sources {
        ci: Some(RecordedCi {
            state: Some("failed".to_owned()),
            request: Some(8007),
            at: at(),
            head: None,
        }),
        ..quiet()
    };
    assert_eq!(
        needs_you(&failed),
        vec![FolderNeedsYou::CheckFailed {
            request: 8007,
            check: String::new(),
            at: at(),
        }]
    );

    let behind = Sources {
        behind: Some(12),
        changed: Some(7),
        ..quiet()
    };
    assert_eq!(
        needs_you(&behind),
        vec![FolderNeedsYou::BehindDirty {
            behind: 12,
            changed: 7
        }]
    );

    let unwired = Sources {
        plane_layers: layers(&["claude", "codex"]),
        folder_layers: layers(&["claude"]),
        ..quiet()
    };
    assert_eq!(
        needs_you(&unwired),
        vec![FolderNeedsYou::Unwired {
            layer: "codex".to_owned()
        }]
    );

    assert_eq!(needs_you(&quiet()), vec![]);
}

/// What does not need the person: a request still checking, or with checks failing on the
/// forge but none recorded; one whose mergeability is not known; a `ci` that did not fail; a
/// failed `ci` naming no request; behind with nothing changed, changes not behind, and changes a
/// chat is in to finish.
#[test]
fn a_source_that_says_nothing_to_do_yields_no_fact() {
    for request in [
        open(1, Mergeable::Clean, Checks::Running),
        open(2, Mergeable::Clean, Checks::None),
        open(3, Mergeable::Clean, Checks::Failing),
        open(4, Mergeable::Unknown, Checks::Passing),
    ] {
        let sources = Sources {
            request: Some(request.clone()),
            ..quiet()
        };
        assert_eq!(needs_you(&sources), vec![], "{request:?}");
    }
    for (state, request) in [
        (Some("success"), Some(9)),
        (Some("running"), Some(9)),
        (None, Some(9)),
        (Some("failed"), None),
    ] {
        let sources = Sources {
            ci: Some(RecordedCi {
                state: state.map(str::to_owned),
                request,
                at: at(),
                head: None,
            }),
            ..quiet()
        };
        assert_eq!(needs_you(&sources), vec![], "{state:?} {request:?}");
    }
    for (behind, changed, chat_in_it) in [
        (Some(3), Some(0), false),
        (Some(0), Some(3), false),
        (None, Some(3), false),
        (Some(3), None, false),
        (Some(3), Some(3), true),
    ] {
        let sources = Sources {
            behind,
            changed,
            chat_in_it,
            ..quiet()
        };
        assert_eq!(needs_you(&sources), vec![], "{behind:?} {changed:?}");
    }
}

/// **An open request's checks are the CI recorded for it** (#8855, D28.35): where the request
/// itself says nothing of its checks, as `by_head` never does, the folder's recorded pipeline
/// stands for them, but only when it names that same request. So a clean request whose
/// recorded CI passed waits on a merge, and one whose CI is still running, or recorded for
/// another request, or whose mergeability is not known, does not.
#[test]
fn an_open_request_s_checks_are_the_ci_recorded_for_it() {
    let with = |mergeable, state: &str, request| Sources {
        request: Some(open(8005, mergeable, Checks::None)),
        ci: Some(RecordedCi {
            state: Some(state.to_owned()),
            request: Some(request),
            at: at(),
            head: Some(TIP.to_owned()),
        }),
        tip: Some(TIP.to_owned()),
        ..quiet()
    };
    assert_eq!(
        needs_you(&with(Mergeable::Clean, "success", 8005)),
        vec![FolderNeedsYou::MergeWaiting { request: 8005 }],
        "clean, and the CI recorded for it passed"
    );
    assert_eq!(
        needs_you(&with(Mergeable::Clean, "running", 8005)),
        vec![],
        "its CI still runs"
    );
    assert_eq!(
        needs_you(&with(Mergeable::Clean, "success", 8004)),
        vec![],
        "the CI recorded is another request's"
    );
    assert_eq!(
        needs_you(&with(Mergeable::Unknown, "success", 8005)),
        vec![],
        "Unknown stays Unknown: nothing is offered on a guess"
    );
    let said = Sources {
        request: Some(open(8005, Mergeable::Clean, Checks::Running)),
        ..with(Mergeable::Clean, "success", 8005)
    };
    assert_eq!(
        needs_you(&said),
        vec![],
        "checks the request itself carries are not overruled by the record"
    );
}

/// **The recorded CI stands for the checks only at the folder's own tip** (#8855, the #8988
/// review): the refresh records which commit its word is about, and a clean request waits on a
/// merge only where that commit is the folder's tip, and the commit the forge last named as the
/// request's head, where it named one. A push or a force-push after the refresh, a local
/// commit not yet pushed, and a record that names no commit all leave the checks unknown, so
/// no Merge is offered on a word about another commit.
#[test]
fn the_recorded_ci_stands_for_the_checks_only_at_the_folder_s_tip() {
    let at_tip = |recorded: Option<&str>, tip: Option<&str>, forge: Option<&str>| Sources {
        request: Some(OpenRequest {
            head: forge.map(str::to_owned),
            ..open(8005, Mergeable::Clean, Checks::None)
        }),
        ci: Some(RecordedCi {
            state: Some("success".to_owned()),
            request: Some(8005),
            at: at(),
            head: recorded.map(str::to_owned),
        }),
        tip: tip.map(str::to_owned),
        ..quiet()
    };
    assert_eq!(
        needs_you(&at_tip(Some(TIP), Some(TIP), Some(TIP))),
        [FolderNeedsYou::MergeWaiting { request: 8005 }],
        "the record, the folder and the forge name one commit"
    );
    assert_eq!(
        needs_you(&at_tip(Some(TIP), Some(TIP), None)),
        [FolderNeedsYou::MergeWaiting { request: 8005 }],
        "the forge named no head: the record and the folder agree"
    );
    assert_eq!(
        needs_you(&at_tip(Some(TIP), Some(OTHER), Some(OTHER))),
        [],
        "pushed after the refresh: the record is about the commit before"
    );
    assert_eq!(
        needs_you(&at_tip(Some(OTHER), Some(TIP), Some(TIP))),
        [],
        "force-pushed after the refresh: the record is about a commit the branch left"
    );
    assert_eq!(
        needs_you(&at_tip(Some(TIP), Some(OTHER), Some(TIP))),
        [],
        "a local commit not yet pushed: the checks never ran on it"
    );
    assert_eq!(
        needs_you(&at_tip(Some(TIP), Some(TIP), Some(OTHER))),
        [],
        "pushed to the request from elsewhere, not fetched here: the forge's head moved on"
    );
    assert_eq!(
        needs_you(&at_tip(None, Some(TIP), Some(TIP))),
        [],
        "a record that names no commit, as Python's entries"
    );
    assert_eq!(
        needs_you(&at_tip(Some(TIP), None, Some(TIP))),
        [],
        "a folder whose tip could not be read"
    );
}

/// **Two facts on a row follow the urgency order** (R-287, D4.9): whatever order the sources
/// are read in, Conflict, CheckFailed, BehindDirty, Unwired, MergeWaiting.
#[test]
fn two_facts_on_a_row_follow_the_urgency_order() {
    let unwired_and_conflict = Sources {
        request: Some(open(8005, Mergeable::Conflicts, Checks::Passing)),
        plane_layers: layers(&["claude", "codex"]),
        folder_layers: layers(&["claude"]),
        ..quiet()
    };
    assert_eq!(
        needs_you(&unwired_and_conflict),
        vec![
            FolderNeedsYou::Conflict { request: 8005 },
            FolderNeedsYou::Unwired {
                layer: "codex".to_owned()
            },
        ]
    );

    let waiting_behind_and_failed = Sources {
        request: Some(open(8006, Mergeable::Clean, Checks::Passing)),
        ci: Some(RecordedCi {
            state: Some("failed".to_owned()),
            request: Some(8006),
            at: at(),
            head: None,
        }),
        behind: Some(2),
        changed: Some(1),
        ..quiet()
    };
    assert_eq!(
        needs_you(&waiting_behind_and_failed),
        vec![
            FolderNeedsYou::CheckFailed {
                request: 8006,
                check: String::new(),
                at: at(),
            },
            FolderNeedsYou::BehindDirty {
                behind: 2,
                changed: 1
            },
            FolderNeedsYou::MergeWaiting { request: 8006 },
        ]
    );

    // The order is the kinds' own, so any list sorts the same way.
    let mut shuffled = vec![
        FolderNeedsYou::MergeWaiting { request: 1 },
        FolderNeedsYou::Unwired {
            layer: "codex".to_owned(),
        },
        FolderNeedsYou::BehindDirty {
            behind: 1,
            changed: 1,
        },
        FolderNeedsYou::Conflict { request: 1 },
    ];
    in_urgency_order(&mut shuffled);
    assert_eq!(
        shuffled,
        vec![
            FolderNeedsYou::Conflict { request: 1 },
            FolderNeedsYou::BehindDirty {
                behind: 1,
                changed: 1,
            },
            FolderNeedsYou::Unwired {
                layer: "codex".to_owned(),
            },
            FolderNeedsYou::MergeWaiting { request: 1 },
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// R-288.

/// **Unwired shows only when the plane has a layer the folder lacks** (R-288, D8.5): a folder
/// matching the plane, or carrying more than it, shows nothing; one missing two says each.
#[test]
fn unwired_shows_only_when_the_plane_has_a_layer_the_folder_lacks() {
    let matching = Sources {
        plane_layers: layers(&["claude", "codex"]),
        folder_layers: layers(&["codex", "claude"]),
        ..quiet()
    };
    assert_eq!(needs_you(&matching), vec![]);

    let more = Sources {
        plane_layers: layers(&["claude"]),
        folder_layers: layers(&["claude", "codex"]),
        ..quiet()
    };
    assert_eq!(needs_you(&more), vec![]);

    let none = Sources {
        plane_layers: layers(&[]),
        folder_layers: layers(&[]),
        ..quiet()
    };
    assert_eq!(needs_you(&none), vec![]);

    let lacks_two = Sources {
        plane_layers: layers(&["claude", "codex", "gemini"]),
        folder_layers: layers(&["codex"]),
        ..quiet()
    };
    assert_eq!(
        needs_you(&lacks_two),
        vec![
            FolderNeedsYou::Unwired {
                layer: "claude".to_owned()
            },
            FolderNeedsYou::Unwired {
                layer: "gemini".to_owned()
            },
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// R-293, R-120's badge half.

fn a_row(branch: &str, state: FolderState) -> FolderRow {
    FolderRow {
        id: format!("branch 6:purlis/{branch}"),
        kind: RowKind::Branch,
        repo: "purlis".to_owned(),
        piece: Some(branch.to_owned()),
        branch: Some(branch.to_owned()),
        path: Some(format!("/plane/.worktrees/purlis/{branch}")),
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

fn a_repo(repo: &str, clone: CloneState, folders: Vec<FolderRow>) -> RepoFolders {
    RepoFolders {
        repo: repo.to_owned(),
        clone,
        subtotal: Totals::default(),
        head: None,
        folders,
    }
}

fn failed_clone() -> CloneState {
    CloneState::Failed(Reason {
        kind: ReasonKind::Failed,
        in_window: "git could not reach the forge".to_owned(),
        next_step: None,
        act: None,
    })
}

/// A workspace whose counts are `tally`'s over its rows, as the app assembles it.
fn a_workspace(repos: Vec<RepoFolders>) -> WorkspaceRepos {
    let (counts, totals) =
        crate::reposmodel::tally(repos.iter().flat_map(|repo| &repo.folders), &|_| false);
    WorkspaceRepos {
        workspace: "smart-ide".to_owned(),
        read: ReadState::Read { at: at() },
        totals,
        counts,
        repos,
        removed: vec![],
        earlier: 0,
        notices: vec![],
    }
}

fn needing(branch: &str, one: FolderNeedsYou) -> FolderRow {
    a_row(branch, FolderState::NeedsYou(vec![one]))
}

/// The prototype's `FailedClone` fixture, in the model's shape: three needs-you rows, one
/// failed clone, and around them rows that need nothing, a set-aside one among them.
fn three_and_a_failed_clone() -> WorkspaceRepos {
    a_workspace(vec![
        a_repo(
            "purlis",
            CloneState::Cloned,
            vec![
                needing("a-conflict", FolderNeedsYou::Conflict { request: 8005 }),
                needing(
                    "a-failed-check",
                    FolderNeedsYou::CheckFailed {
                        request: 8006,
                        check: "stories (WebKit)".to_owned(),
                        at: at(),
                    },
                ),
                a_row("working", FolderState::Working),
                a_row(
                    "set-aside",
                    FolderState::Finished(Removal::SetAside {
                        why: SetAsideWhy::ChangedAfterRemoval,
                        path: "/plane/.purlis/trash/set-aside".to_owned(),
                    }),
                ),
                a_row("finished", FolderState::Finished(Removal::Due)),
                a_row("not-read", FolderState::NotRead),
            ],
        ),
        a_repo(
            "purlis-forge",
            CloneState::Cloned,
            vec![needing(
                "merge-waiting",
                FolderNeedsYou::MergeWaiting { request: 8007 },
            )],
        ),
        a_repo("purlis-forge-lock-verify-1", failed_clone(), vec![]),
        a_repo("not-cloned", CloneState::NotCloned, vec![]),
        a_repo("cloning", CloneState::Cloning { percent: 40 }, vec![]),
    ])
}

/// **The badge counts needs-you rows and failed clones, in one place** (R-293, D8.4, D11.4):
/// exactly 4 for 3 rows and 1 failed clone. A set-aside row adds nothing to it (R-120's badge
/// half, from A3b.2), and nor does a clone not made or still cloning.
#[test]
fn the_badge_counts_needs_you_and_failed_clones_in_one_place() {
    let ws = three_and_a_failed_clone();
    assert_eq!(ws.counts.needs_you, 3);
    assert_eq!(ws.counts.set_aside, 1);
    assert_eq!(badge(&ws), 4);

    let model = crate::reposmodel::ReposModel {
        workspaces: vec![ws.clone(), ws],
        disks: vec![],
        proposal: None,
        merge_watch: crate::reposmodel::MergeWatchState::NotYet,
        generation: 1,
        view_is_mounted: false,
        set_aside_notices: Vec::new(),
        badge: 0,
    };
    assert_eq!(badge_of(&model), 8);

    let nothing = a_workspace(vec![a_repo(
        "purlis",
        CloneState::Cloned,
        vec![a_row(
            "set-aside",
            FolderState::Finished(Removal::SetAside {
                why: SetAsideWhy::Unexpected,
                path: "/p".to_owned(),
            }),
        )],
    )]);
    assert_eq!(
        nothing.counts,
        Counts {
            finished: 1,
            set_aside: 1,
            ..Counts::default()
        }
    );
    assert_eq!(badge(&nothing), 0);
}

// ---------------------------------------------------------------------------------------------
// R-286 and R-454's later parts.

/// **The needs smoke cases run in Rust** (R-286, R-454): the prototype's `needsAction`, each
/// needs-you kind's one act and its verb, is [`NeedsAct`]'s; its `needsCount`, "4 things need
/// you" for the failed-clone fixture, is [`badge`]'s. Ported by hand: the prototype's files are
/// not in the tree past `2a4fe37d6b`, so there is no file here to read them from.
#[test]
fn the_needs_smoke_cases_run_in_rust() {
    use crate::reposmodel::NeedsAct;
    // `needsAction`: conflict Resolve, check-failed See check, merge-waiting Merge,
    // behind-dirty Start a chat, unwired Wire again.
    let cases = [
        (FolderNeedsYou::Conflict { request: 1 }, "resolve"),
        (
            FolderNeedsYou::CheckFailed {
                request: 1,
                check: "c".to_owned(),
                at: at(),
            },
            "openCheck",
        ),
        (FolderNeedsYou::MergeWaiting { request: 1 }, "mergeWorktree"),
        (
            FolderNeedsYou::BehindDirty {
                behind: 1,
                changed: 1,
            },
            "startChat",
        ),
        (
            FolderNeedsYou::Unwired {
                layer: "codex".to_owned(),
            },
            "wireAgain",
        ),
    ];
    for (need, verb) in cases {
        assert_eq!(NeedsAct::of(&need).verb(), verb, "{need:?}");
    }
    // `needsCount`: "4 things need you" on the failed-clone fixture.
    assert_eq!(badge(&three_and_a_failed_clone()), 4);
}

/// **An open request is read from the RequestCache** (R-287, design §4.3): an `Open` answer
/// kept for the branch, with how it merges and its checks; a merged, closed or no request, or a
/// clone the cache does not know, has none.
#[test]
fn the_open_request_is_the_request_cache_s() {
    use crate::finished::{CacheKey, Request, RequestCache};
    use crate::forge::Kind;
    let cache = RequestCache::default();
    cache.bind("ws", "api", Kind::GitLab, "gitlab.com", "acme/api");
    let key = |branch: &str| CacheKey::new(Kind::GitLab, "gitlab.com", "acme/api", branch);
    cache.keep(
        key("open"),
        Request::Open {
            number: 12,
            mergeable: Mergeable::Conflicts,
            checks: Checks::None,
            head: None,
        },
    );
    cache.keep(
        key("merged"),
        Request::Merged {
            number: 13,
            head: "a".repeat(40),
            head_ref: "refs/merge-requests/13/head".to_owned(),
            base: None,
        },
    );
    cache.keep(key("none"), Request::None);

    assert_eq!(
        open_request(&cache, "ws", "api", "open"),
        Some(open(12, Mergeable::Conflicts, Checks::None))
    );
    for branch in ["merged", "none", "never-asked"] {
        assert_eq!(open_request(&cache, "ws", "api", branch), None, "{branch}");
    }
    assert_eq!(open_request(&cache, "ws", "web", "open"), None);
}

// ---------------------------------------------------------------------------------------------
// R-611.

/// **A change's branch offers Land the change, and no merge** (R-611, D21.1): a row whose merge
/// act is Merge, on a branch that belongs to a `purlis change`, carries "Land the change…" in
/// its place, by its own verb; a row in no change keeps Merge, and another act stays as it is,
/// in a change or not.
#[test]
fn a_change_s_branch_offers_land_the_change_in_merge_s_place() {
    use crate::reposmodel::{Act, NeedsAct, Now, words};
    let now = Now {
        at: at(),
        zone: jiff::tz::TimeZone::UTC,
    };
    let said = |row: &FolderRow| words(row, &crate::sweep::Limits::default(), &now);
    let waiting = needing(
        "in-a-change",
        FolderNeedsYou::MergeWaiting { request: 8005 },
    );
    let merge = Some(Act::Offer(NeedsAct::MergeWorktree.offer(&waiting.id)));
    let land = Some(Act::Offer(NeedsAct::LandChange.offer(&waiting.id)));
    assert_eq!(said(&waiting).act, merge);
    assert_eq!(NeedsAct::LandChange.verb(), "landChange");

    let mut in_a_change = said(&waiting);
    in_change(&mut in_a_change, &waiting.id, Some("billing-v2"));
    assert_eq!(in_a_change.act, land);

    let mut in_none = said(&waiting);
    in_change(&mut in_none, &waiting.id, None);
    assert_eq!(
        in_none.act, merge,
        "a branch in no change still carries Merge"
    );

    let conflict = needing("conflict", FolderNeedsYou::Conflict { request: 8006 });
    let mut resolving = said(&conflict);
    in_change(&mut resolving, &conflict.id, Some("billing-v2"));
    assert_eq!(
        resolving.act,
        Some(Act::Offer(NeedsAct::Resolve.offer(&conflict.id))),
        "only a merge is landed instead"
    );
}

/// **Merge and Land the change wake once the checks have their source** (#8855, D28.35): an
/// open request as `by_head` keeps it, which says nothing of its checks, with the CI recorded
/// for it passed and its mergeability read clean, makes the row's act Merge, and Land the change
/// on a change's branch.
#[test]
fn a_clean_request_whose_recorded_ci_passed_offers_merge_or_land_the_change() {
    use crate::reposmodel::{Act, NeedsAct, Now, words};
    let now = Now {
        at: at(),
        zone: jiff::tz::TimeZone::UTC,
    };
    let sources = Sources {
        request: Some(open(8005, Mergeable::Clean, Checks::None)),
        ci: Some(RecordedCi {
            state: Some("success".to_owned()),
            request: Some(8005),
            at: at(),
            head: Some(TIP.to_owned()),
        }),
        tip: Some(TIP.to_owned()),
        ..quiet()
    };
    let needs = needs_you(&sources);
    let [one] = needs.as_slice() else {
        panic!("one fact, not {needs:?}");
    };
    let row = needing("in-a-change", one.clone());
    let mut said = words(&row, &crate::sweep::Limits::default(), &now);
    assert_eq!(
        said.act,
        Some(Act::Offer(NeedsAct::MergeWorktree.offer(&row.id)))
    );
    in_change(&mut said, &row.id, Some("billing-v2"));
    assert_eq!(
        said.act,
        Some(Act::Offer(NeedsAct::LandChange.offer(&row.id)))
    );
}
