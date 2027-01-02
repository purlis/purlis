// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task on a pull request's branch, on a Docker pool** (#10313): the branch is on the forge
//! already, and main has moved since this machine last fetched. On the runner the chat's
//! `purlis worktree update --fetch-only` leaves the forge's main where its folder reads it, its
//! `update --merge` brings that in, and its commit is pushed to the same branch, over nothing.
//!
//! The forge is the stand-in the pool set-up tests use, behind the app's own route. Two things of
//! the push are not under test here and stand in: the person's Allow for the branch is written as
//! the window writes it, and the gate that reads a push for CI files lets it by.

#![cfg(all(unix, feature = "forge-wiring"))]

use purlis_core::forge::createdbranches::{CreatedBranch, Via, record_via};

use super::*;
use crate::forgeroute::{self, RunnerSandbox};

const WORKSPACE: &str = "app";
const CLONE: &str = "web";
const PIECE: &str = "review-notes-1a2b";
const BRANCH: &str = "fix-login";
const ORIGIN: &str = "https://github.com/acme/app.git";

/// The chat's id and its run's, which its route and its Allow are keyed by.
const CHAT: &str = "01JAEX1ST1NG00000000000001";
const RUN: &str = "01JAEX1ST1NG00000000000002";

/// A fetch, a merge and a push over a link, on a busy runner.
const LONG: Duration = Duration::from_secs(180);

/// What the chat's program does in the folder it starts in, saying how each step came out.
const PROGRAM: &str = "#!/bin/sh\n\
    [ \"$1\" = login ] && [ \"$2\" = status ] && exit 0\n\
    for word in \"$@\"; do [ \"$word\" = --version ] && { echo 'codex-cli 0.147.0'; exit 0; }; done\n\
    said() { if [ \"$1\" = 0 ]; then echo \"$2-OK.\"; else echo \"$2-FAILED.\"; fi; }\n\
    echo \"ON-$(git branch --show-current).\"\n\
    purlis worktree update --fetch-only; said $? FETCH\n\
    echo \"MAIN-$(git rev-parse --verify --short=12 origin/main).\"\n\
    purlis worktree update --merge; said $? MERGE\n\
    echo mine > mine.txt\n\
    purlis worktree commit -m 'mine' mine.txt; said $? COMMIT\n\
    purlis worktree push; said $? PUSH\n\
    read line\n";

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
    let (target, machine, pool, _again) = a_window_again_on_a_pool_of(&image, docker);

    // The forge, with the pull request's branch on it, and the person's clone as last fetched.
    let forge = tempfile::tempdir().expect("the stand-in forge's folder");
    let fake = fake_forge::FakeForge::new(forge.path());
    let clone = target.root.join("workspaces").join(WORKSPACE).join(CLONE);
    std::fs::create_dir_all(&clone).expect("its clone");
    let routes = tempfile::Builder::new()
        .prefix("fr")
        .tempdir_in("/tmp")
        .expect("the routes' folder");
    forgeroute::install_for_a_test(
        routes.path().to_path_buf(),
        PathBuf::from(purlis()),
        forgeroute::stand_in::seams_that_push(&fake, &clone, &machine.config),
    );
    let theirs = fake.push_from_elsewhere(BRANCH, "theirs.txt", "theirs\n");
    git(&clone, &["init", "-q", "-b", "main"]);
    git(&clone, &["config", "user.name", "Person"]);
    git(&clone, &["config", "user.email", "person@example.invalid"]);
    git(&clone, &["remote", "add", "origin", ORIGIN]);
    let every_branch = "+refs/heads/*:refs/remotes/origin/*";
    let bare = fake.bare().display().to_string();
    git(&clone, &["fetch", "-q", &bare, every_branch]);
    git(&clone, &["reset", "-q", "--hard", "origin/main"]);

    // The folder a dispatch with `--in worktree@fix-login` stands its task in.
    let added = purlis_core::worktree::add_on(
        &target.root,
        WORKSPACE,
        CLONE,
        PIECE,
        ("origin", BRANCH),
        "main",
        &|_, _, _| Ok(()),
        &purlis_core::worktree::frees_none,
    )
    .expect("a folder on the branch");
    assert_eq!(git(&added.path, &["rev-parse", "HEAD"]), theirs);

    // Main moves on the forge, and nothing here fetches it: only the runner can bring it.
    let main = fake.push_from_elsewhere("main", "news.txt", "news\n");
    assert_ne!(git(&clone, &["rev-parse", "origin/main"]), main);

    // The person allowed this chat the branch, as *Let this chat push it* records it.
    record_via(
        &machine.config,
        &purlis_core::scaffold::planefile::id_to_hold_by(&target.root).expect("the project's id"),
        CHAT,
        &[CreatedBranch {
            host: "github.com".to_owned(),
            repo: "acme/app".to_owned(),
            repo_id: Some(forgeroute::stand_in::REPO_ID),
            branch: BRANCH.to_owned(),
            tip: theirs.clone(),
            fast_forward_only: false,
        }],
        Some(Via::Allow),
    )
    .expect("the Allow is recorded");

    let bin = tempfile::tempdir().expect("a folder for the harness");
    let program = stand_in::program(bin.path(), "codex", PROGRAM);
    a_profile_of(&target, "codex", "work", &program);

    // Its route, made for the pool's runner as the window makes it at such a chat's start.
    let peer = forgeroute::pairings::pool_runner_of(&machine.config, &pool)
        .expect("the pool's runner is paired");
    let route = forgeroute::guard_pool_runner(&peer, CHAT, RUN, &target.root, RunnerSandbox::On)
        .expect("no pin refuses it")
        .expect("it has a route");
    let (route, sent) = forgeroute::forwarded::read_into_its_start(route);
    let id = target
        .sessions
        .open_named(
            None,
            &crate::host::Named {
                chat: Some(CHAT.to_owned()),
                run: Some(RUN.to_owned()),
                workspace: Some(WORKSPACE.to_owned()),
                folder: Some(added.path.clone()),
                forge: Some(sent.expect("its start carries the route")),
                ..named("bring it up to date", false)
            },
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .expect("the task starts on the runner")
        .number;
    route
        .expect("the route")
        .commit(forgeroute::ChatSession::new(&target.root, id));
    let pane = Pane::on(&target, id);

    pane.shows(&format!("ON-{BRANCH}."));
    pane.shows_within("FETCH-OK.", LONG);
    pane.shows(&format!("MAIN-{}.", &main[..12]));
    pane.shows_within("MERGE-OK.", LONG);
    pane.shows_within("COMMIT-OK.", LONG);
    pane.shows_within("PUSH-OK.", LONG);

    // On the forge: the pull request's commits, main's, and the chat's, none of them lost.
    let tip = fake.tip(BRANCH).expect("the branch is on the forge");
    assert_eq!(
        git(fake.bare(), &["log", "-1", "--format=%s", &tip]),
        "mine"
    );
    for below in [&theirs, &main] {
        assert_ne!(below, &tip);
        // Panics where it is not an ancestor.
        git(fake.bare(), &["merge-base", "--is-ancestor", below, &tip]);
    }
    assert_eq!(fake.tip("main"), Some(main), "main is as it was");
    target.sessions.close(id).expect("it closes");
}
