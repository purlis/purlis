// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10175: a task on a pool's runner whose own push fails has its branch pushed from this
//! machine. The desktop already keeps every branch of the runner's under
//! `refs/remotes/<pool>/<branch>` (#2046, #9796); the push sends that commit as the forge's
//! `<branch>`, with the scan and the checks a push of a branch folder has, and never over
//! commits the forge has that the runner's branch does not.

use super::*;

const POOL: &str = "builds";

/// A value purlis's scan refuses, spelled so this file holds none.
fn a_token() -> String {
    format!("ghp_{}", "aB3dE5gH7".repeat(4))
}

/// The runner's branch `branch`: `files` committed on the forge's `main` in a checkout of the
/// runner's own, then fetched into the world's clone as the desktop fetches it, under
/// `refs/remotes/<pool>/`. Answers its commit.
fn on_the_runner(w: &World, branch: &str, files: &[(&str, &str)]) -> String {
    let runner = w.plane.parent().unwrap().join(format!("runner-{branch}"));
    let url = format!("file://{}", w.forge.display());
    git(
        w.plane.parent().unwrap(),
        &["clone", "-q", &url, runner.to_str().unwrap()],
    );
    // `-B`: a branch named as the forge's default is one the checkout already has.
    git(&runner, &["checkout", "-q", "-B", branch]);
    for (file, text) in files {
        write(&runner, file, text);
        git(&runner, &["add", file]);
        // The commit hook would refuse a token; the push's scan is what is under test.
        git(
            &runner,
            &[
                "-c",
                "user.name=Runner",
                "-c",
                "user.email=runner",
                "commit",
                "-q",
                "--no-verify",
                "-m",
                file,
            ],
        );
    }
    let tip = out(&runner, &["rev-parse", "HEAD"]);
    git(
        &w.clone,
        &[
            "fetch",
            "-q",
            runner.to_str().unwrap(),
            &format!("+refs/heads/{branch}:refs/remotes/{POOL}/{branch}"),
        ],
    );
    tip
}

fn push_home(w: &World, branch: &str) -> (u8, Option<String>, String) {
    let mut lines = Vec::new();
    let (code, sent) = brokered(|| {
        pieceupdate::push_from_a_runner(
            &pieceupdate::FromARunner {
                root: &w.plane,
                ws: WS,
                repo: REPO,
                pool: POOL,
                branch,
            },
            &Reach::default(),
            &mut |line| lines.push(line),
        )
    });
    (code, sent, said(&lines))
}

fn forge_lists(w: &World, branch: &str) -> bool {
    !out(&w.forge, &["for-each-ref", &format!("refs/heads/{branch}")]).is_empty()
}

#[test]
fn a_runners_branch_as_this_machine_fetched_it_is_pushed_to_the_forge_under_its_name() {
    purlis_core::unsteered!();
    let w = world();
    let tip = on_the_runner(&w, "task-1", &[("one.txt", "one\n"), ("two.txt", "two\n")]);
    let before = out(&w.clone, &["for-each-ref", "refs/heads"]);

    let (code, sent, said) = push_home(&w, "task-1");

    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "task-1"), tip);
    assert_eq!(sent.as_deref(), Some(tip.as_str()), "{said}");
    assert!(
        said.contains(&tip[..12]),
        "the commit pushed is not named: {said}"
    );
    assert_eq!(
        out(&w.clone, &["for-each-ref", "refs/heads"]),
        before,
        "the push made or moved a branch of this machine's clone"
    );
}

#[test]
fn a_runners_branch_is_not_pushed_over_commits_the_forge_has_that_it_does_not() {
    purlis_core::unsteered!();
    let w = world();
    on_the_runner(&w, "task-1", &[("one.txt", "one\n")]);
    they_push_to_a_new(&w, "task-1");
    let theirs = forge_has(&w, "task-1");

    let (code, sent, said) = push_home(&w, "task-1");

    assert_eq!(code, 1, "{said}");
    assert_eq!(sent, None);
    assert_eq!(forge_has(&w, "task-1"), theirs, "the forge's branch moved");
}

#[test]
fn a_runners_branch_that_adds_a_secret_is_refused_by_the_usual_scan_and_not_pushed() {
    purlis_core::unsteered!();
    let w = world();
    on_the_runner(
        &w,
        "task-1",
        &[
            ("ok.txt", "ok\n"),
            ("app.env", &format!("TOKEN={}\n", a_token())),
        ],
    );

    let (code, sent, said) = push_home(&w, "task-1");

    assert_eq!(code, 1, "{said}");
    assert_eq!(sent, None);
    assert!(said.contains("app.env"), "{said}");
    assert!(!forge_lists(&w, "task-1"), "the branch reached the forge");
}

#[test]
fn a_runners_branch_named_as_the_forges_default_is_not_pushed() {
    purlis_core::unsteered!();
    let w = world();
    on_the_runner(&w, "main", &[("one.txt", "one\n")]);
    let main = forge_has(&w, "main");

    let (code, _, said) = push_home(&w, "main");

    assert_eq!(code, 1, "{said}");
    assert_eq!(forge_has(&w, "main"), main);
}

#[test]
fn a_branch_this_machine_never_fetched_from_the_runner_is_refused_saying_so() {
    purlis_core::unsteered!();
    let w = world();

    let (code, sent, said) = push_home(&w, "task-1");

    assert_eq!(code, 1, "{said}");
    assert_eq!(sent, None);
    assert!(said.contains(POOL), "{said}");
    assert!(!forge_lists(&w, "task-1"));
}

/// Someone else's commit on a branch `branch` of the forge's, made off `main`.
fn they_push_to_a_new(w: &World, branch: &str) {
    git(&w.theirs, &["checkout", "-q", "-b", branch, "origin/main"]);
    commit_in(&w.theirs, "theirs-on-branch.txt", "theirs\n");
    git(
        &w.theirs,
        &["push", "-q", "origin", &format!("HEAD:{branch}")],
    );
    git(&w.theirs, &["checkout", "-q", "main"]);
}
