// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! F3 (#8165): what the Repos view says of a removal (R-163, R-164).

use super::*;
use crate::reposmodel::SetAsideNote;
use crate::sweep::{BranchFate, ClearedBecause, LastCommit, RemovedWhy};

/// A removal for `why`, its branch `fate`, with nothing known of its size.
fn entry(why: RemovedWhy, fate: BranchFate) -> Entry {
    Entry {
        id: ulid::Ulid::from_parts(1_764_000_000_000, 7),
        ts: "2026-11-29T09:12:03Z".to_owned(),
        repo: "purlis".to_owned(),
        title: None,
        branch_name: "fix-the-login".to_owned(),
        piece: "fix-the-login".to_owned(),
        base: "main".to_owned(),
        last_commit: LastCommit {
            sha: "9f31e19d".to_owned(),
            subject: "Retry once".to_owned(),
            at: "2026-11-28T18:00:00Z".to_owned(),
        },
        checkout_bytes: 1_400_000_000,
        why,
        branch: fate,
        bytes_freed: None,
        restored: None,
        set_aside: None,
    }
}

fn merged(forge: &str) -> RemovedWhy {
    RemovedWhy::PrMerged {
        number: 8015,
        forge: forge.to_owned(),
    }
}

fn elsewhere(into: &str, forge: &str) -> RemovedWhy {
    RemovedWhy::MergedElsewhere {
        number: 12,
        into: into.to_owned(),
        forge: forge.to_owned(),
    }
}

fn closed(forge: &str) -> RemovedWhy {
    RemovedWhy::ClosedPushed {
        number: 9,
        forge: forge.to_owned(),
    }
}

fn cleared(because: ClearedBecause) -> RemovedWhy {
    RemovedWhy::BuildOutputsCleared { because }
}

/// The sentence alone: a branch that is `Gone` adds no clause, and no size is known.
fn sentence(why: RemovedWhy) -> String {
    why_said(&entry(why, BranchFate::Gone))
}

#[test]
fn each_removed_line_says_why_it_was_safe() {
    for (why, said) in [
        (merged("github"), "Pull request #8015 merged"),
        (merged("gitlab"), "Merge request #8015 merged"),
        (RemovedWhy::OnBase, "Its commits are on main"),
        (
            RemovedWhy::Carried,
            "Its changes are in main, by a squash merge",
        ),
        (RemovedWhy::InHistory, "Its changes are in main"),
        (
            closed("github"),
            "Pull request #9 closed, and its commits are pushed",
        ),
        (
            closed("gitlab"),
            "Merge request #9 closed, and its commits are pushed",
        ),
        (
            elsewhere("release", "github"),
            "Pull request #12 merged into `release`",
        ),
        (
            elsewhere("release", "gitlab"),
            "Merge request #12 merged into `release`",
        ),
        (RemovedWhy::NothingLeft, "Nothing was left in it"),
        (RemovedWhy::NoBranch, "It was on no branch"),
        (RemovedWhy::YouRemoved, "You removed it"),
        (RemovedWhy::YouDeletedBranch, "You deleted the branch"),
        (RemovedWhy::ByChat { chat: 3 }, "Removed by chat 3"),
        (RemovedWhy::FromTerminal, "Removed from a terminal"),
        (RemovedWhy::YouDiscarded, "You discarded it"),
        (
            cleared(ClearedBecause::Pressure),
            "Build outputs cleared · disk was low",
        ),
        (
            cleared(ClearedBecause::ReachedBase),
            "Build outputs cleared · its commits are on main",
        ),
        (
            cleared(ClearedBecause::ChatEnded),
            "Build outputs cleared · its chat ended",
        ),
        (
            cleared(ClearedBecause::You),
            "You cleared its build outputs",
        ),
    ] {
        assert_eq!(sentence(why.clone()), said, "{why:?}");
    }

    let on_develop = Entry {
        base: "develop".to_owned(),
        ..entry(RemovedWhy::OnBase, BranchFate::Gone)
    };
    assert_eq!(why_said(&on_develop), "Its commits are on develop");
    let titled = Entry {
        title: Some("Fix the login".to_owned()),
        ..entry(RemovedWhy::ByChat { chat: 3 }, BranchFate::Gone)
    };
    assert_eq!(why_said(&titled), "Removed by “Fix the login”");
}

#[test]
fn removed_words_compose_the_branch_clause_and_the_gb_once() {
    const KEPT: &str = " · branch kept on this machine";
    const DELETED: &str = " · branch deleted on this machine";
    let freed = |why, fate, bytes| {
        why_said(&Entry {
            bytes_freed: Some(bytes),
            ..entry(why, fate)
        })
    };
    let gb = 1_000_000_000;
    assert_eq!(
        freed(merged("github"), BranchFate::Deleted, 28 * gb),
        format!("Pull request #8015 merged{DELETED} · 28 GB")
    );
    assert_eq!(
        freed(RemovedWhy::YouRemoved, BranchFate::Kept, 28 * gb),
        format!("You removed it{KEPT} · 28 GB")
    );
    // Not freed yet: no size is said, and none is made up.
    assert_eq!(
        why_said(&entry(RemovedWhy::YouRemoved, BranchFate::Kept)),
        format!("You removed it{KEPT}")
    );
    // The sentence already says what became of the branch, or there was none.
    for (why, fate, said) in [
        (
            RemovedWhy::YouDeletedBranch,
            BranchFate::Deleted,
            "You deleted the branch · 28 GB",
        ),
        (
            RemovedWhy::NoBranch,
            BranchFate::Kept,
            "It was on no branch · 28 GB",
        ),
    ] {
        assert_eq!(freed(why, fate, 28 * gb), said);
    }
    // A clearing removed no folder, so it says nothing of the branch it kept.
    for (because, said) in [
        (
            ClearedBecause::Pressure,
            "Build outputs cleared · disk was low · 28 GB",
        ),
        (
            ClearedBecause::ReachedBase,
            "Build outputs cleared · its commits are on main · 28 GB",
        ),
        (ClearedBecause::You, "You cleared its build outputs · 28 GB"),
    ] {
        assert_eq!(freed(cleared(because), BranchFate::Kept, 28 * gb), said);
    }
    assert_eq!(
        clearings_said(4, 112e9),
        "Build outputs cleared in 4 folders · 112 GB"
    );
    assert_eq!(
        clearings_said(1, 28e9),
        "Build outputs cleared in 1 folder · 28 GB"
    );
}

/// Lines written before #8165 filled them hold no forge, no branch a request merged into and,
/// where none was recorded, no base: each still reads as a whole sentence, and none guesses.
#[test]
fn a_line_with_empty_fields_still_reads_well() {
    assert_eq!(sentence(merged("")), "Pull request #8015 merged");
    assert_eq!(
        sentence(elsewhere("", "")),
        "Pull request #12 merged into another branch"
    );
    assert_eq!(
        sentence(closed("")),
        "Pull request #9 closed, and its commits are pushed"
    );
    for (why, said) in [
        (RemovedWhy::OnBase, "Its commits are on its base branch"),
        (
            RemovedWhy::Carried,
            "Its changes are in its base branch, by a squash merge",
        ),
        (RemovedWhy::InHistory, "Its changes are in its base branch"),
        (
            cleared(ClearedBecause::ReachedBase),
            "Build outputs cleared · its commits are on its base branch",
        ),
    ] {
        let no_base = Entry {
            base: String::new(),
            ..entry(why, BranchFate::Gone)
        };
        assert_eq!(why_said(&no_base), said);
    }
    let blank_title = Entry {
        title: Some(" ".to_owned()),
        ..entry(RemovedWhy::ByChat { chat: 3 }, BranchFate::Gone)
    };
    assert_eq!(why_said(&blank_title), "Removed by chat 3");
}

#[test]
fn removed_words_name_no_pr_no_mr_and_no_command() {
    // R-164's lint, over every sentence a line can be said with.
    let whys = [
        merged("github"),
        merged("gitlab"),
        elsewhere("release", "github"),
        elsewhere("release", "gitlab"),
        elsewhere("", ""),
        RemovedWhy::OnBase,
        RemovedWhy::Carried,
        RemovedWhy::InHistory,
        closed("github"),
        closed("gitlab"),
        RemovedWhy::NothingLeft,
        RemovedWhy::NoBranch,
        RemovedWhy::YouRemoved,
        RemovedWhy::YouDeletedBranch,
        RemovedWhy::YouDiscarded,
        RemovedWhy::ByChat { chat: 3 },
        RemovedWhy::ByChat { chat: 0 },
        RemovedWhy::FromTerminal,
        RemovedWhy::Fetched,
        cleared(ClearedBecause::ReachedBase),
        cleared(ClearedBecause::Pressure),
        cleared(ClearedBecause::ChatEnded),
        cleared(ClearedBecause::You),
    ];
    let mut said: Vec<String> = whys
        .iter()
        .flat_map(|why| {
            [BranchFate::Kept, BranchFate::Deleted, BranchFate::Gone].map(|fate| {
                let mut one = entry(why.clone(), fate);
                one.bytes_freed = Some(28_000_000_000);
                why_said(&one)
            })
        })
        .collect();
    said.push(clearings_said(4, 112e9));
    for one in &said {
        assert!(!one.is_empty());
        for word in one.split(|c: char| !c.is_alphanumeric()) {
            let lower = word.to_lowercase();
            let refused = [
                "pr", "prs", "mr", "mrs", "git", "purlis", "charter", "gh", "glab",
            ];
            assert!(!refused.contains(&lower.as_str()), "{word}: {one}");
            let commands = ["worktree", "prune", "rm"];
            assert!(!commands.contains(&lower.as_str()), "{word}: {one}");
        }
    }
}

#[test]
fn a_removed_entry_is_filled_from_its_records() {
    // R-289: the store's own files, its joined lines and its set-aside mark, read as the sweeper
    // reads them.
    use crate::sweep::intent::StateRecords;
    use crate::sweep::removed::Removed;
    use crate::sweep::{
        Mark, Marked, Place, PlaceRoot, Records, SetAsideWhy, Step, Trigger, Writer,
    };

    let dir = tempfile::tempdir().expect("a folder");
    let (state, plane) = (dir.path().join("state"), dir.path().join("plane"));
    std::fs::create_dir_all(&state).expect("its app state");
    let now: jiff::Timestamp = "2026-11-29T12:00:00Z".parse().expect("a time");
    let id = ulid::Ulid::from_parts(
        u64::try_from(now.as_millisecond()).expect("ms") - 9_000_000,
        7,
    );
    let marked = Marked {
        ts: "2026-11-29T09:12:03Z".to_owned(),
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "fix-the-login-1a2b".to_owned(),
        branch: "fix-the-login".to_owned(),
        judged_tip: "9f31e19d".to_owned(),
        base: "develop".to_owned(),
        fate: BranchFate::Kept,
        last_commit: LastCommit {
            sha: "9f31e19d".to_owned(),
            subject: "Retry once".to_owned(),
            at: "2026-11-28T18:00:00Z".to_owned(),
        },
        checkout_bytes: 1_400_000_000,
        why: merged("gitlab"),
        trigger: Trigger::You,
        title: None,
        by: "you".to_owned(),
        writer: Writer { pid: 1 },
    };
    let mark = Mark {
        id,
        folder: marked.folder(),
    };
    let records = StateRecords::reading(&state, &plane);
    records
        .step(&mark, Step::Marked(Box::new(marked.clone())))
        .expect("marked");
    let removed = Removed::at(&state);
    removed
        .append("alpha", &marked.removed_line(id, BranchFate::Kept))
        .expect("its line");
    removed
        .freed("alpha", id, 28_000_000_000, now)
        .expect("freed");
    removed
        .branch_for("alpha", id, BranchFate::Deleted, now)
        .expect("corrected");
    let entry_at = format!("trash/{id}/fix-the-login-1a2b");
    std::fs::create_dir_all(state.join(&entry_at)).expect("its entry");
    for step in [
        Step::Removed {
            ts: "2026-11-29T09:12:04Z".to_owned(),
        },
        Step::SetAside {
            ts: "2026-11-29T09:12:05Z".to_owned(),
            at: Place {
                at: PlaceRoot::State,
                path: entry_at.clone(),
            },
            why: SetAsideWhy::ChangedAfterRemoval,
        },
    ] {
        records.step(&mark, step).expect("recorded");
    }

    let read = records
        .removed_of("alpha", now, crate::sweep::Limits::default().keep_for)
        .expect("Removed");
    let line = heard("alpha", &read.entries[0], true);

    assert_eq!(line.folder, marked.folder());
    assert_eq!(
        line.entry,
        RemovedEntry {
            id: id.to_string(),
            at: "2026-11-29T09:12:03Z".parse().expect("a time"),
            repo: "api".to_owned(),
            title: None,
            branch_name: "fix-the-login".to_owned(),
            last_commit: Some(Commit {
                sha: "9f31e19d".to_owned(),
                subject: "Retry once".to_owned(),
                at: "2026-11-28T18:00:00Z".parse().expect("a time"),
            }),
            name: "Fix the login".to_owned(),
            why_said: "Merge request #8015 merged · branch deleted on this machine · 28 GB"
                .to_owned(),
            freed: Some(28e9),
            why: merged("gitlab"),
            branch: BranchFate::Deleted,
            tip_moved: false,
            restore: RemovedRestore::Cannot(crate::reposmodel::Reason {
                kind: crate::reposmodel::ReasonKind::CannotRestore,
                in_window: "Delete it first.".to_owned(),
                next_step: None,
                act: None,
            }),
            set_aside: Some(SetAsideNote {
                why: SetAsideWhy::ChangedAfterRemoval,
                path: state.join(&entry_at).display().to_string(),
            }),
            busy: None,
            row: Some("branch 3:api/fix-the-login".to_owned()),
        }
    );
}

#[test]
fn a_line_a_chat_removed_is_named_by_its_folder_not_by_the_chat() {
    let mut by_chat = entry(RemovedWhy::ByChat { chat: 3 }, BranchFate::Kept);
    by_chat.title = Some("Tidy the repo".to_owned());
    let line = heard("alpha", &by_chat, true);
    assert_eq!(line.entry.name, "Fix the login");
    assert_eq!(
        line.entry.title, None,
        "the chat's title is not its folder's"
    );
    assert!(
        line.entry
            .why_said
            .starts_with("Removed by “Tidy the repo”")
    );
}

#[test]
fn a_clearing_has_no_restore_and_a_commit_kept_in_part_is_none() {
    let mut line = entry(cleared(ClearedBecause::You), BranchFate::Kept);
    line.last_commit.at = String::new();
    let heard = heard("alpha", &line, false);
    assert_eq!(heard.entry.restore, RemovedRestore::None);
    assert_eq!(heard.entry.last_commit, None, "no time is made up (D28.11)");
    assert!(!heard.took_the_folder());
    assert_eq!(heard.entry.row, None, "no row became it");
}
