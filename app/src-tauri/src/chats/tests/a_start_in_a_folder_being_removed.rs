// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's start in a folder purlis is removing is refused** (A2.3, R-127, UI.8): the
//! window is told so in its own words, and no session is opened, on a profile or on none; the
//! person's own shell there, and a start in the folder beside it, go on.

use purlis_core::engine::Size;
use purlis_core::reopen::Chat;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{self, Folder, Mark, Records as _, Step};

use super::Chats;
use super::tests::a_shell_ready;
use crate::host::pretend::Pretend;

const SIZE: Size = Size {
    columns: 80,
    rows: 24,
};

/// A mark of `folder`, as another removal writes it.
fn marked(folder: &Folder) -> Step {
    Step::Marked(Box::new(sweep::Marked {
        ts: "2026-12-02T09:00:00Z".to_owned(),
        ws: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
        branch: folder.piece.clone(),
        judged_tip: String::new(),
        base: "main".to_owned(),
        fate: sweep::BranchFate::Kept,
        last_commit: sweep::LastCommit {
            sha: String::new(),
            subject: String::new(),
            at: String::new(),
        },
        checkout_bytes: 0,
        why: sweep::RemovedWhy::YouRemoved,
        trigger: sweep::Trigger::You,
        title: None,
        by: "you".to_owned(),
        writer: sweep::Writer { pid: 1 },
    }))
}

#[test]
fn a_chat_s_start_in_a_folder_being_removed_is_refused_in_the_window_s_words() {
    let tmp = tempfile::tempdir().expect("a directory");
    let root = tmp.path().canonicalize().expect("a real path");
    std::fs::write(root.join("charter.toml"), "schema = 1\n").expect("the marker");
    let folder_at = |piece: &str| {
        let at = root.join("workspaces/alpha/.worktrees/api").join(piece);
        std::fs::create_dir_all(&at).expect("the folder");
        at
    };
    let (done, other) = (folder_at("done"), folder_at("other"));
    purlis_core::prune::records_for(&root, false, false, jiff::Timestamp::now())
        .expect("the state is made");
    let records = StateRecords::at(&purlis_core::appstate::dir(&root).expect("the state"));
    let mark = Mark {
        id: ulid::Ulid::from_parts(1_795_943_523_000, 1),
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "done".to_owned(),
        },
    };
    let _held = records.lock_mark(&mark).expect("read").expect("free");
    records.step(&mark, marked(&mark.folder)).expect("marked");

    let host = Pretend::default();
    let chats = Chats::on_host(Box::new(|_| {}), Box::new(host.clone()), root.clone());
    let chat = |cwd: &std::path::Path| Chat {
        cwd: Some(cwd.to_path_buf()),
        ..super::tests::chat("/bin/sh", "c", None)
    };

    let refused = chats
        .start_ready(&chat(&done), &a_shell_ready(), SIZE)
        .expect_err("refused");
    assert_eq!(
        refused,
        "purlis is removing this folder. Start the chat on a new branch."
    );
    assert!(host.openings().is_empty(), "a session was opened");
    // A chat on no profile is refused the same.
    let refused = chats
        .start(&chat(&done), SIZE)
        .expect_err("refused on no profile");
    assert_eq!(
        refused,
        "purlis is removing this folder. Start the chat on a new branch."
    );
    assert!(host.openings().is_empty(), "a session was opened");
    // The person's own shell there is not held (ADR 0027, amended 2026-11-29).
    chats
        .start_operator_shell(&chat(&done), SIZE)
        .expect("the person's shell starts");
    assert_eq!(host.openings().len(), 1);

    chats
        .start_ready(&chat(&other), &a_shell_ready(), SIZE)
        .expect("the folder beside it starts");
    assert_eq!(host.openings().len(), 2);
}
