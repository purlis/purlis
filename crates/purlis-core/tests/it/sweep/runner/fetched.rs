// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch folder whose work its desktop says it fetched** (#10328, ADR 0078 as amended
//! 2026-12-30), as a runner's host is asked to let it go: over the same bench as its clearings.

use std::path::{Path, PathBuf};

use purlis_core::eventlog;
use purlis_core::sweep::FOLDER_GONE_KIND;
use purlis_host::Clears as _;
use purlis_session_protocol::session::{FetchedFolder, FolderCameTo};

use super::{Bench, PROJECT, REPO, WS};
use crate::support::git;

mod a_folder_anything_else_is_in_stays_and_says_what;
mod a_folder_goes_at_the_commit_its_desktop_fetched;
mod a_folder_not_named_is_never_guessed;
mod a_folder_with_a_chat_in_it_stays;
mod a_name_from_the_link_reaches_no_other_folder;
mod a_removal_the_last_host_left_half_done_is_settled;
mod one_folder_is_acted_on_by_one_at_a_time;
mod what_holds_the_disk_is_measured_again_once_a_folder_went;

/// A bench with room to spare, a folder `one` that a chat ended in, with a commit of its own and a
/// `target/`, and that commit.
pub fn worked_in() -> (Bench, PathBuf, String) {
    let bench = Bench::new(300, 400);
    let one = bench.built("one", 1);
    let commit = committed(&one, "work.txt");
    bench.clock.set_wall(bench.used() + 60_000);
    bench.knows("worked-in-it", &one, true);
    (bench, one, commit)
}

/// Commits a new file `name` in the folder at `at`; the commit.
pub fn committed(at: &Path, name: &str) -> String {
    std::fs::write(at.join(name), "done\n").unwrap();
    git(at, &["add", name]);
    git(at, &["commit", "-q", "-m", name]);
    said(at, &["rev-parse", "HEAD"])
}

/// What git answers in `at`.
pub fn said(at: &Path, args: &[&str]) -> String {
    let mut asked = std::process::Command::new("git");
    let out = purlis_core::forklock::output(asked.arg("-C").arg(at).args(args)).unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// The folder `piece`, on the branch of its name, whose desktop fetched `commit`.
pub fn fetched(piece: &str, commit: &str) -> FetchedFolder {
    FetchedFolder {
        workspace: WS.to_owned(),
        repo: REPO.to_owned(),
        folder: Some(piece.to_owned()),
        but: None,
        branch: piece.to_owned(),
        commit: commit.to_owned(),
    }
}

/// What becomes of `asked`.
pub fn ask(bench: &Bench, asked: &FetchedFolder) -> FolderCameTo {
    let came = bench.runner.fetched(&bench.host, &bench.plane, asked);
    assert_eq!(bench.host.held.lock().unwrap().0, 0, "every hold is let go");
    came
}

/// Why `asked` stays; it is an error for it to go.
pub fn kept(bench: &Bench, asked: &FetchedFolder) -> String {
    match ask(bench, asked) {
        FolderCameTo::Kept { why, .. } => why,
        other => panic!("it was to stay: {other:?}"),
    }
}

/// The clone every folder of the bench is cut from.
pub fn clone_of(bench: &Bench) -> PathBuf {
    bench.plane.join("workspaces").join(WS).join(REPO)
}

/// Whether the clone still has the branch `name`.
pub fn has_branch(bench: &Bench, name: &str) -> bool {
    !said(
        &clone_of(bench),
        &["for-each-ref", &format!("refs/heads/{name}")],
    )
    .is_empty()
}

/// The removals in the runner's event log: each one's folder, branch and commit.
pub fn gone_in_the_log(bench: &Bench) -> Vec<(String, String, String)> {
    let device = purlis_core::machine::device_id(&bench.root.join("config")).unwrap();
    eventlog::read(&bench.root.join("data").join("events").join(device))
        .unwrap_or_default()
        .into_iter()
        .filter(|event| event.kind == FOLDER_GONE_KIND)
        .map(|event| {
            assert_eq!(event.body["project"], PROJECT);
            let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
            (
                text(&event.body["folder"]["piece"]),
                text(&event.body["branch"]),
                text(&event.body["commit"]),
            )
        })
        .collect()
}
