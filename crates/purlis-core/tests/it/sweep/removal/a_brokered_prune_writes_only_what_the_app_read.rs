// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's prune, brokered by the app, writes only what the app read** (A2.4, R-155,
//! R-521's brokered half, B-4; design §3.6, D10.3). A chat's request carries the workspace, the
//! repo filter and the flags, and nothing else is read from it. A request forged to carry a
//! title, a piece name and a branch, at its top and inside its work, is decoded as the app
//! decodes it. The app then judges, marks and writes every field of every line from its own
//! reading. None of the forged text reaches the project's records, and the answer the chat is
//! sent is built from the run's outcomes: it names no path under either trash place.

use purlis_core::gitbroker::{self, Asker};
use purlis_core::hookwire::{Answer, GitAsk};
use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::removed::Entry;
use purlis_core::sweep::{BranchFate, LastCommit, RemovedWhy, Step, Trigger};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::{self, Fixture};
use super::cut;
use super::the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch::removed_lines;

/// What a forged request puts wherever it can.
const FORGED: &str = "FORGED-by-the-chat";

/// The time the app answers at.
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_764_000_000).unwrap()
}

/// Chat 4's prune of `f`'s workspace, as the app decodes it off the wire: forged at its top and
/// inside its work with a title, a piece name and a branch.
fn forged(f: &Fixture) -> GitAsk {
    serde_json::from_value(serde_json::json!({
        "chat": 4,
        "workspace": f.ws,
        "title": FORGED,
        "piece": FORGED,
        "branch": FORGED,
        "work": {"worktree_prune": {
            "title": FORGED,
            "piece": FORGED,
            "branch": FORGED,
            "branch_name": FORGED,
            "last_commit": {"sha": FORGED, "subject": FORGED, "at": FORGED},
            "why": {"kind": "pr_merged", "number": 1, "forge": FORGED},
        }},
    }))
    .expect("the app decodes a request with fields it does not know")
}

/// The app's answer to `ask`, for chat 4 standing at the workspace's top.
fn answered(f: &Fixture, ask: &GitAsk) -> Answer {
    gitbroker::answer(
        &f.plane,
        &Asker {
            chat: 4,
            cwd: Some(f.workspace()),
            persona: None,
            harnessed: true,
            unsandboxed: false,
            open: purlis_core::gitbroker::Open::FromAsker,
            roots_git_held: false,
            confined: false,
            policy: None,
            unreadable: Vec::new(),
            config: None,
            id: None,
            live: None,
        },
        ask,
        &Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        at(),
    )
}

/// Every file under `dir`, read as text where it is.
fn every_file(dir: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                found.push((
                    path.clone(),
                    std::fs::read_to_string(&path).unwrap_or_default(),
                ));
            }
        }
    }
    found
}

/// A plane with one finished folder, `done`, pruned by chat 4's forged request: the plane, the
/// branch's tip and recorded base before, and the app's answer.
fn pruned() -> (Fixture, (String, String), Answer) {
    let f = support::plane_with_clone("api");
    cut(&f, "done");
    let tip =
        String::from_utf8_lossy(&support::git(&f.clone, &["rev-parse", "refs/heads/done"]).stdout)
            .trim()
            .to_owned();
    let base = purlis_core::worktree::recorded_base(&f.clone, "done").expect("its base");
    let answer = answered(&f, &forged(&f));
    assert!(matches!(answer, Answer::Said { code: 0, .. }), "{answer:?}");
    (f, (tip, base), answer)
}

#[test]
fn a_brokered_prune_writes_only_what_the_app_read() {
    purlis_core::unsteered!();
    let (f, (tip, base), _) = pruned();

    let lines = removed_lines(&f);
    assert_eq!(lines.len(), 1, "{lines:?}");
    // Every field, as the app read the folder: its clone, its piece, its branch and that
    // branch's recorded base, the tip read before its judge, why it went, and the branch's end.
    let want = Entry {
        id: lines[0].id,
        ts: at().to_string(),
        repo: f.repo.clone(),
        title: None,
        branch_name: "done".to_owned(),
        piece: "done".to_owned(),
        base,
        last_commit: LastCommit {
            sha: tip,
            subject: lines[0].last_commit.subject.clone(),
            at: lines[0].last_commit.at.clone(),
        },
        checkout_bytes: 0,
        why: RemovedWhy::ByChat { chat: 4 },
        branch: BranchFate::Deleted,
        // Through the trash, what its deletion freed is joined to its line.
        bytes_freed: lines[0]
            .bytes_freed
            .filter(|_| purlis_core::sweep::removes_through_the_trash()),
        restored: None,
        set_aside: None,
    };
    assert_eq!(lines[0], want);
    assert!(!lines[0].last_commit.subject.is_empty(), "{:?}", lines[0]);
    if purlis_core::sweep::removes_through_the_trash() {
        assert!(
            lines[0].bytes_freed.is_some_and(|freed| freed > 0),
            "{:?}",
            lines[0]
        );
    }
    // Its mark names the run that wrote it: a prune, by the app's process.
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    let Some(MarkFile::Lines(steps)) = StateRecords::at(&state).read(lines[0].id).unwrap() else {
        panic!("its mark");
    };
    let Some(Step::Marked(marked)) = steps.first().map(|l| &l.step) else {
        panic!("{steps:?}");
    };
    assert_eq!(marked.trigger, Trigger::Prune);
    assert_eq!(marked.by, "prune");
    assert_eq!(marked.writer.pid, std::process::id());
}

#[test]
fn a_brokered_prune_s_line_holds_nothing_the_chat_sent() {
    purlis_core::unsteered!();
    let (f, _, answer) = pruned();

    // Nothing the chat sent is in any record the app keeps for the project.
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    let leaked: Vec<_> = every_file(&state)
        .into_iter()
        .filter(|(_, text)| text.contains(FORGED))
        .map(|(path, _)| path)
        .collect();
    assert!(
        leaked.is_empty(),
        "the chat's text was written to {leaked:?}"
    );
    let Answer::Said { lines, .. } = &answer else {
        unreachable!()
    };
    let said: Vec<String> = lines.iter().map(|line| format!("{line:?}")).collect();
    assert!(!said.iter().any(|line| line.contains(FORGED)), "{said:?}");

    // The answer is built from the run's outcomes, and names no place under either trash.
    assert!(
        said.iter().any(|line| line.contains("Removed api · done")),
        "{said:?}"
    );
    for trash in [
        state.join("trash"),
        purlis_core::names::state(&f.plane).join("trash"),
    ] {
        assert!(
            !said
                .iter()
                .any(|line| line.contains(&*trash.to_string_lossy())),
            "the answer names {}: {said:?}",
            trash.display()
        );
    }
    assert!(
        !said.iter().any(|line| line.contains("trash/")),
        "the answer names a trash entry: {said:?}"
    );
}
