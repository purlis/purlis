// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task with a branch folder of its own, started on a Docker pool** (#9608), from the start
//! to its commit on the person's machine: the runner's host checks the branch out, the chat in
//! it commits with `purlis worktree commit`, and the commit comes back onto the branch here.

use super::*;

const WORKSPACE: &str = "app";
const CLONE: &str = "web";
const TASK: &str = "fix-login-1a2b";
const ORIGIN: &str = "https://forge.example.invalid/acme/web.git";

/// What the chat's program does in the folder it starts in: says where it is, writes a file and
/// commits it as a sandboxed chat commits.
const PROGRAM: &str = "#!/bin/sh\n\
    [ \"$1\" = login ] && [ \"$2\" = status ] && exit 0\n\
    for word in \"$@\"; do [ \"$word\" = --version ] && { echo 'codex-cli 0.147.0'; exit 0; }; done\n\
    echo \"ON $(git branch --show-current).\"\n\
    echo \"FROM $(git remote get-url origin).\"\n\
    echo done > task.txt\n\
    if purlis worktree commit -m 'the task' task.txt; then echo 'COMMITTED.'; else echo 'REFUSED.'; fi\n\
    read line\n";

fn git(dir: &Path, args: &[&str]) -> String {
    let done =
        purlis_core::worktree::git::run(dir, args, Duration::from_secs(30)).expect("git runs");
    assert!(done.ok(), "git {args:?} failed: {}", done.err);
    done.line().to_owned()
}

/// Run by the parity job, which names a runner image; elsewhere it runs nothing.
#[test]
fn in_a_docker_pool() {
    let Ok(image) = std::env::var(DOCKER_POOL_IMAGE) else {
        assert!(
            std::env::var_os(PARITY).is_none(),
            "{PARITY} is set and {DOCKER_POOL_IMAGE} names no runner image: the parity job built none"
        );
        return;
    };
    let docker = purlis_core::dockerpool::Docker::at(
        std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()),
    );
    let (target, machine, pool, again) = a_window_again_on_a_pool_of(&image, docker);

    // The person's clone, and the branch folder purlis cut in it for the task.
    let clone = target.root.join("workspaces").join(WORKSPACE).join(CLONE);
    std::fs::create_dir_all(&clone).expect("its clone");
    git(&clone, &["init", "-q", "-b", "main"]);
    git(&clone, &["config", "user.name", "Person"]);
    git(&clone, &["config", "user.email", "person@example.invalid"]);
    git(&clone, &["config", "commit.gpgsign", "false"]);
    git(&clone, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&clone, &["remote", "add", "origin", ORIGIN]);
    let tree = target
        .root
        .join("workspaces")
        .join(WORKSPACE)
        .join(".worktrees")
        .join(CLONE)
        .join(TASK);
    std::fs::create_dir_all(tree.parent().expect("a parent")).expect("its folder");
    git(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            TASK,
            &tree.display().to_string(),
        ],
    );
    let bin = tempfile::tempdir().expect("a folder for the harness");
    let program = stand_in::program(bin.path(), "codex", PROGRAM);
    a_profile_of(&target, "codex", "work", &program);

    let id = target
        .sessions
        .open_named(
            None,
            &crate::host::Named {
                workspace: Some(WORKSPACE.to_owned()),
                folder: Some(tree.clone()),
                ..named("the task", false)
            },
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .expect("the task starts on the runner")
        .number;
    let pane = Pane::on(&target, id);

    pane.shows(&format!("ON {TASK}."));
    pane.shows(&format!("FROM {ORIGIN}."));
    pane.shows("COMMITTED.");

    // As a window started again fetches what its pool owes, once the task's chat has ended:
    // the first window's links go before the second names itself.
    target.sessions.close(id).expect("it closes");
    again.cut();
    assert_eq!(
        again
            .sessions_of(&target.root)
            .fetches_back_from(&pool, WORKSPACE),
        Vec::<String>::new()
    );
    assert_eq!(
        git(&tree, &["log", "-1", "--format=%s by %an <%ae>"]),
        "the task by Person <person@example.invalid>",
        "the task's commit is on its branch here; the runner was {:?}, and the clone holds:\n{}",
        purlis_core::poollogins::Bound::read(&machine.config, &pool).map(|_| "the person's own"),
        purlis_core::worktree::git::run(&clone, &["for-each-ref"], Duration::from_secs(30))
            .expect("git runs")
            .out
    );
    assert_eq!(git(&tree, &["status", "--porcelain"]), "");
}
