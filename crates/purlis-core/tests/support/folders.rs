// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Branch folders for the tests of finished folders (ADR 0110): one cut for a task with its
//! dispatch record, a request squash-merged past a branch's tip, what git ignores in every
//! folder of a clone, whether a branch is there, and a line of what a command said as text.

use std::path::Path;

use purlis_core::chatpiece::Cut;
use purlis_core::dispatchplace::{self, Repo};
use purlis_core::dispatchrecord;
use purlis_core::repocmd::Say;
use purlis_core::worktree::git::Isolated;

use super::{Fixture, git};

/// **A request whose head is `branch` and one commit more, squash-merged** (#5439): the commit
/// `extra` is made where `branch`'s folder does not see it, and it changes `changed`, a file the
/// tip has, so the tip's files are not what landed. The tip is then neither on its base nor
/// carried. Answers the head's commit, which the clone has; the head's branch and folder are
/// gone, as a forge's merge leaves them.
pub fn squash_merged_past(f: &Fixture, branch: &str, changed: &str, extra: &str) -> String {
    git(&f.clone, &["branch", "-q", "pr-head", branch]);
    let head_tree = f.workspace().join("pr-head-tree");
    let at = head_tree.to_str().unwrap();
    git(&f.clone, &["worktree", "add", "-q", at, "pr-head"]);
    std::fs::write(head_tree.join(changed), format!("{changed}, reviewed\n")).unwrap();
    f.commit(&head_tree, extra);
    let head = String::from_utf8_lossy(&git(&head_tree, &["rev-parse", "HEAD"]).stdout)
        .trim()
        .to_owned();
    git(&f.clone, &["merge", "-q", "--squash", "pr-head"]);
    git(&f.clone, &["commit", "-q", "-m", "squashed request 7"]);
    git(&f.clone, &["worktree", "remove", "--force", at]);
    git(&f.clone, &["branch", "-q", "-D", "pr-head"]);
    head
}

/// A folder cut for the task `task` as a dispatch cuts one, its record stored, ended or still
/// running.
pub fn task_folder(f: &Fixture, task: &str, ended: bool) -> Cut {
    let id = dispatchrecord::mint();
    let repo = Repo {
        workspace: f.ws.clone(),
        repo: f.repo.clone(),
        piece: None,
        from_default: false,
        on: None,
        branch: None,
    };
    let cut = dispatchplace::cut(&f.plane, &repo, task, &id, &Isolated::default()).expect("cut");
    task_record(f, id, &cut.repo, &cut.piece, &cut.branch, task, ended);
    cut
}

/// The record `id` of the task `task`, running unless `ended`, whose place is `f`'s folder
/// `piece` of `repo` on `branch`.
pub fn task_record(
    f: &Fixture,
    id: String,
    repo: &str,
    piece: &str,
    branch: &str,
    task: &str,
    ended: bool,
) {
    use dispatchrecord::{Asker, ChatRef, Mode, Opening, Place, Worker, Worktree};
    let chat = |number: u32, name: &str| ChatRef {
        chat: number,
        id: None,
        name: name.to_owned(),
        persona: None,
    };
    let now = jiff::Timestamp::now();
    dispatchrecord::open_as(
        &f.plane,
        id.clone(),
        Opening {
            mode: Mode::Task,
            asker: Asker {
                chat: chat(1, "steward 1"),
                workspace: Some(f.ws.clone()),
                by_person: false,
                session_record: None,
                rest: Default::default(),
            },
            persona: None,
            worker: Worker {
                chat: chat(7, task),
                harness: None,
                profile: None,
                session_record: None,
                rest: Default::default(),
            },
            task: Some(task.to_owned()),
            place: Place {
                workspace: Some(f.ws.clone()),
                folder: None,
                worktree: Some(Worktree {
                    repo: repo.to_owned(),
                    piece: piece.to_owned(),
                    branch: Some(branch.to_owned()),
                    there_before: false,
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                rest: Default::default(),
            },
            brief: "b".to_owned(),
            report_owed: true,
        },
        now,
    )
    .expect("a record");
    if ended {
        dispatchrecord::close(&f.plane, &id, dispatchrecord::Ending::default(), now).unwrap();
    }
}

/// `rule` added to what the clone's git ignores, in every folder of it.
pub fn excluding(f: &Fixture, rule: &str) {
    use std::io::Write;
    std::fs::create_dir_all(f.clone.join(".git/info")).unwrap();
    let mut exclude = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(f.clone.join(".git/info/exclude"))
        .unwrap();
    writeln!(exclude, "{rule}").unwrap();
}

/// Whether the clone at `clone` has the local branch `branch`.
pub fn has_branch(clone: &Path, branch: &str) -> bool {
    let mut ask = super::unsigned();
    ask.arg("-C").arg(clone).args([
        "show-ref",
        "--verify",
        "--quiet",
        &format!("refs/heads/{branch}"),
    ]);
    purlis_core::forklock::output(&mut ask)
        .expect("git runs")
        .status
        .success()
}

/// A line of what a command said, as its text.
pub fn spoken(line: &Say) -> String {
    match line {
        Say::Info(t) | Say::Done(t) | Say::Warn(t) | Say::Fail(t) | Say::Plain(t) => t.to_string(),
        Say::Out(t) => t.clone(),
    }
}
