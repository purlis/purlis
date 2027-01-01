// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task waiting on its request** ([`Owed::Waiting`]), for a test: the one shape every test
//! of the waiting state starts from. Nothing in the app puts a task into it yet.

use std::path::Path;

use super::{
    Asker, ChatRef, Mode, Opening, Place, Record, Worker, Worktree, open, read, starts_waiting,
};
use crate::reopen::{HandedFrom, Owed};

/// The number of the request the task waits on.
pub const REQUEST: u64 = 4_123;

/// What a task waiting on [`REQUEST`] owes.
pub const WAITING: Owed = Owed::Waiting { request: REQUEST };

/// The branch purlis cut for the task.
pub const BRANCH: &str = "task/work-1";

/// The ids of the asking chat and of the task's chat.
pub const ASKER: &str = "01K6ASKER0000000000000000A";
pub const TASK: &str = "01K6W0RKER000000000000000B";

/// A task that reported while its request was open, and waits on it.
#[derive(Debug, Clone)]
pub struct WaitingFixture {
    /// Its dispatch record, as stored: not ended.
    pub record: Record,
    /// What its chat's own record says of it.
    pub from: HandedFrom,
}

/// **A task of [`ASKER`]'s in the project at `root`, waiting on [`REQUEST`]**: its dispatch
/// record is written, on [`BRANCH`], in the asking chat's own workspace and persona.
pub fn waiting_task_fixture(root: &Path) -> WaitingFixture {
    let chat = |number: u32, id: &str, name: &str| ChatRef {
        chat: number,
        id: Some(id.to_owned()),
        name: name.to_owned(),
        persona: Some("builder".to_owned()),
    };
    let opening = Opening {
        mode: Mode::Task,
        asker: Asker {
            chat: chat(3, ASKER, "builder 3"),
            workspace: Some("alpha".to_owned()),
            ..Asker::default()
        },
        persona: Some("builder".to_owned()),
        worker: Worker {
            chat: chat(7, TASK, "build the form"),
            ..Worker::default()
        },
        task: Some("build the form".to_owned()),
        place: Place {
            workspace: Some("alpha".to_owned()),
            folder: None,
            worktree: Some(Worktree {
                repo: "app".to_owned(),
                piece: "work-1".to_owned(),
                branch: Some(BRANCH.to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            }),
            rest: Default::default(),
        },
        brief: "Build the form.".to_owned(),
        report_owed: true,
    };
    let opened = open(root, opening, jiff::Timestamp::UNIX_EPOCH).expect("its record is written");
    assert!(starts_waiting(root, &opened.id, REQUEST).expect("it says it waits"));
    let record = read(root, &opened.id).expect("its record");
    WaitingFixture {
        record,
        from: HandedFrom {
            chat: 3,
            id: Some(ASKER.to_owned()),
            name: "builder 3".to_owned(),
            workspace: crate::active::Place::Workspace("alpha".to_owned()),
            report: WAITING,
            mode: crate::reopen::Mode::Task,
            depth: 1,
            root: Some(ASKER.to_owned()),
            above: Some(vec![Some("builder".to_owned())]),
            by_person: false,
            long: false,
            policy: None,
        },
    }
}
