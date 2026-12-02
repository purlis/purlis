// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A brokered prune keeps a folder an open chat stands in** (A2.4, R-133, the review of
//! #8144's follow-up 219; design §3.4 step 2): a chat's prune the app runs reads who is open as
//! the sweep reads it, the live chats' claims and where each open chat stands. A chat standing
//! in a finished folder with no claim on it keeps that folder: its mark, where one is taken, is
//! released and nothing of it is removed. Where the app cannot tell where open chats stand
//! (its session host did not answer, or a chat has no id), every folder is kept.

use purlis_core::gitbroker::{self, Asker};
use purlis_core::hookwire::{Answer, GitAsk, GitWork};
use purlis_core::worktree::git::Isolated;

use super::super::super::support;
use super::cut;
use super::the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch::{
    marks_of, removed_lines,
};

/// Chat 4's prune of a workspace whose one folder, `done`, is finished, from the workspace's
/// top, where the app reads open chats as standing at `stand_at(done)`: whether `done` stays,
/// and what the app said.
fn kept(stand_at: impl Fn(&std::path::Path) -> Option<Vec<std::path::PathBuf>>) -> Vec<String> {
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let answer = gitbroker::answer(
        &f.plane,
        &Asker {
            chat: 4,
            cwd: Some(f.workspace()),
            persona: None,
            harnessed: true,
            unsandboxed: false,
            stand_at: stand_at(&done),
            roots_git_held: false,
            policy: None,
            unreadable: Vec::new(),
            config: None,
            id: None,
            live: Some(Vec::new()),
        },
        &GitAsk {
            chat: 4,
            workspace: f.ws.clone(),
            work: GitWork::WorktreePrune {
                repo: None,
                dry_run: false,
                keep_branches: false,
            },
            alive: false,
        },
        &Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
    );

    let Answer::Said { lines, .. } = &answer else {
        panic!("{answer:?}")
    };
    let said: Vec<String> = lines.iter().map(|line| format!("{line:?}")).collect();
    assert!(done.is_dir(), "the folder went: {said:?}");
    assert!(
        !said.iter().any(|line| line.contains("Removed api · done")),
        "{said:?}"
    );
    assert!(removed_lines(&f).is_empty(), "{said:?}");
    for steps in marks_of(&f, "done") {
        assert!(
            !steps
                .iter()
                .any(|step| matches!(step, purlis_core::sweep::Step::GitRemoving { .. })),
            "{steps:?}"
        );
    }
    said
}

#[test]
fn a_brokered_prune_keeps_a_folder_a_chat_stands_in() {
    purlis_core::unsteered!();
    // Chat 5 stands in it, with no claim on it.
    kept(|done| Some(vec![done.to_path_buf()]));
}

#[test]
fn a_brokered_prune_keeps_every_folder_where_who_stands_where_is_not_known() {
    purlis_core::unsteered!();
    kept(|_| None);
}
