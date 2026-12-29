// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What is refused before a chat resumes on the pool it ran on (#9798). Which runner is asked, and
//! in what order, is in the routing's tests.

use purlis_core::codelink::held::{Changed, Held};

use super::*;

fn a_chat(folder: Option<InAFolder>) -> Resuming {
    Resuming {
        number: 7,
        looked_for: Some(Moving {
            workspace: "app".into(),
            profile: "claude".into(),
            conversation: "0d6f3c1e".into(),
        }),
        can_be_carried: true,
        folder,
    }
}

fn in_fix() -> Option<InAFolder> {
    Some(InAFolder {
        repo: "api".into(),
        branch: "fix".into(),
        path: "workspaces/app/.worktrees/api/fix".into(),
    })
}

fn held(project: &str, path: &str, changed: &[&str]) -> Held {
    Held {
        project: project.into(),
        path: path.into(),
        refs: Vec::new(),
        changed: changed
            .iter()
            .map(|path| Changed {
                path: (*path).into(),
                now: Some("blob:0000".into()),
            })
            .collect(),
    }
}

#[test]
fn uncommitted_work_is_looked_for_where_the_chat_works_and_nowhere_else() {
    let all = [
        held("mine", "workspaces/app/.worktrees/api/fix", &[]),
        held("mine", "workspaces/app/.worktrees/api/other", &["a.rs"]),
        held("mine", "workspaces/app/repos/api", &["b.rs"]),
        held("mine", "workspaces/application/api", &["c.rs"]),
        held("another", "workspaces/app/.worktrees/api/fix", &["d.rs"]),
    ];
    let here = tempfile::tempdir().unwrap();
    let of = |held: &[Held], folder| uncommitted(here.path(), held, &[], "mine", &a_chat(folder));

    assert_eq!(of(&all, in_fix()), Uncommitted::None);
    assert_eq!(
        of(&all, None),
        Uncommitted::In("workspaces/app/repos/api".into()),
        "a chat in no branch folder works in its workspace's clones"
    );
    assert_eq!(of(&all[..2], None), Uncommitted::None);
    let dirty = [held("mine", "workspaces/app/.worktrees/api/fix", &["a.rs"])];
    assert_eq!(
        of(&dirty, in_fix()),
        Uncommitted::In("workspaces/app/.worktrees/api/fix".into())
    );
}

/// A list that is not whole says nothing of a folder it leaves out.
#[test]
fn a_folder_a_runner_could_not_list_is_not_said_to_hold_nothing() {
    let here = tempfile::tempdir().unwrap();
    let unread = ["api could not be read".to_owned()];
    let of = |held: &[Held], unread: &[String]| {
        uncommitted(here.path(), held, unread, "mine", &a_chat(in_fix()))
    };
    assert_eq!(
        of(&[], &unread),
        Uncommitted::NotSaid("api could not be read".into())
    );
    // Listed itself, what else was not read is nothing of its.
    let listed = [held("mine", "workspaces/app/.worktrees/api/fix", &[])];
    assert_eq!(of(&listed, &unread), Uncommitted::None);
    // The runner never had the folder.
    assert_eq!(of(&[], &[]), Uncommitted::None);
}

/// **What this machine sent uncommitted, and nobody changed since, is nothing to lose** (#9798): a
/// chat in a clone with changes of the person's own can be reopened.
#[test]
fn a_file_the_runner_holds_as_this_machine_does_is_not_uncommitted_work() {
    let here = tempfile::tempdir().unwrap();
    let repo = here.path().join("workspaces/app/api");
    std::fs::create_dir_all(&repo).unwrap();
    std::os::unix::fs::symlink("theirs", repo.join("a")).unwrap();
    let there = |now: Option<&str>| {
        let mut api = held("mine", "workspaces/app/api", &["a"]);
        api.changed[0].now = now.map(str::to_owned);
        uncommitted(here.path(), &[api], &[], "mine", &a_chat(None))
    };

    assert_eq!(there(Some("link:theirs")), Uncommitted::None);
    let lost = Uncommitted::In("workspaces/app/api".into());
    assert_eq!(there(Some("link:the chat's")), lost);
    assert_eq!(there(None), lost, "the chat deleted it");
}

/// **A chat never goes on from an older commit than its own last** (#9798): its branch here holds
/// what was fetched from the pool, or it is not started.
#[test]
fn a_branch_here_without_the_chats_last_commit_starts_nothing() {
    let project = tempfile::tempdir().unwrap();
    let repo = project.path().join("workspaces/app/api");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let done = purlis_core::worktree::git::run_untimed(&repo, args).expect("git runs");
        assert!(done.ok(), "git {args:?}: {done:?}");
        done.out.trim().to_owned()
    };
    let commit = |words: &str| {
        git(&[
            "-c",
            "user.name=Person",
            "-c",
            "user.email=person",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            words,
        ]);
        git(&["rev-parse", "HEAD"])
    };
    git(&["init", "-q", "-b", "fix", "."]);
    let cut = commit("cut");
    let its_last = commit("the chat's");
    let here = || its_commits_are_here(project.path(), "builds", "app", &a_chat(in_fix()));

    assert!(here().is_err_and(|why| why.contains("fix did not come back")));
    git(&["update-ref", "refs/remotes/builds/fix", &its_last]);
    assert_eq!(here(), Ok(()));
    git(&["update-ref", "refs/heads/fix", &cut]);
    assert!(here().is_err_and(|why| why.contains("They are in builds/fix")));
}
