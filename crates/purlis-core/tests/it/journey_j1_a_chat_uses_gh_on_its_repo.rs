// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Journey J1: a chat uses `gh` on its own repo** (spec-verified-forge §6.3, #8834).
//!
//! The pinned `gh` (`tools/forge-clients.toml`), in exactly a chat's environment, through core's
//! real `ForgeListener` and `Policy::decide`, to the fake forge (`crates/fake-forge`), as
//! `support::gh_route` wires them. Its header's table says what stands in for the app's seams
//! (`FakeObjects`, `Asks`, the default `HoldMerges`, the token in memory, `RefuseEveryPush`), what
//! each skips, and which test covers what is skipped. Each step
//! asserts `gh`'s exit, that nothing said "purlis refused", and the state change in the fake,
//! read back as the person would read it. The fake's clock moves CI and `mergeable`; nothing
//! waits on the wall, and no step asserts on wall time.
//!
//! J1 pushes nothing: the branches it works on are pushed from elsewhere
//! (`FakeForge::push_from_elsewhere`) and recorded as the chat's own, as `purlis worktree push`
//! records them. So the app's `CiPushGate` is not its judge (journey J4 runs that one), and
//! every push that reached this route's gate would be refused.
//!
//! **Run where the pinned `gh` is.** On CI, a pin with no sha256 or a `gh` on `PATH` of another
//! version fails the test, naming the fix (`gh_route::have_pinned_gh`); off CI it says why and
//! skips. It binds a unix socket in `/tmp`, so a sandbox that allows none fails it at its setup.
//!
//! **Every J1 bug of the escaped-defect audit (2026-12-03), and where it is checked:**
//!
//! | Bug | Where |
//! |---|---|
//! | #7544 `gh auth status` said invalid through the route, and own-repo issue search was refused | step 1, step 5 |
//! | #8677 `gh pr edit`'s GraphQL `updatePullRequest` was refused by the proxy's field list | step 2 |
//! | #8023 `gh pr ready` and `gh pr edit` were refused as another repo | step 2 |
//! | #7485 `gh pr create` and `update-branch`'s GraphQL (a parent fragment, `updateMethod`) were refused | step 2, step 3 |
//! | #7680 `gh pr list --author` went through a GraphQL search the scope reader could not attribute | step 4 |
//! | #8619 `gh pr list --search` on the chat's own repo was refused as another repo | step 4 |
//! | #8618 issue search (REST and GraphQL) scoped to the chat's own repo was refused | step 5 |
//! | #8622 `gh issue list --search` and REST issue search were refused as another repo | step 5 |
//! | #8624 nothing carried why a pull request left the merge queue | step 5: read by GraphQL `timelineItems`; REST's `issues/{n}/timeline` stays refused (ADR 0128, amended 2026-12-02) |
//! | #8022 sub-issue and issue-dependency writes were refused | step 5 |
//! | #7679 `gh run view --json jobs` follows an absolute `jobs_url` on the forge's real host name, refused as malformed | step 6 |
//! | #8621 a compare whose branch holds a `/` was refused | step 7 |
//! | #8569 a GraphQL read of the repo's merge queue was refused as another repo | step 7 |
//! | #7494 a reversed pull request (head the default branch) and update-branch could write to the default branch | not this journey: covered by `crates/purlis-core/tests/it/a_chats_forge_proxy_refuses_a_pull_request_from_a_protected_head_and_an_update_branch_that_writes_to_one.rs::a_pull_request_from_the_default_branch_is_refused_in_every_spelling_by_graphql_and_rest` |
//! | #7689 #7686's review follow-ups: labels and milestones with a colon, punctuation, the plain door's `host:port` | not this journey: open, tracked by #7689 itself |
//!
//! Step 8's held merge (#8678) is the spec's, not the audit's: it is checked here all the same.
//! Found while building J1: a ref write through the API is refused without the spec's pointer to
//! `purlis worktree push` (#9035); step 8 checks the refusal, and #9035 turns on the pointer.

use std::time::Duration;

use fake_forge::{Conclusion, Job, Plan};
use serde_json::Value;

use crate::support::gh_route::{GhRoute, REPO, TOKEN, have_pinned_gh};

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// A JSON field as text, for a message.
fn text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

#[test]
fn journey_j1_a_chat_uses_gh_on_its_repo() {
    purlis_core::unsteered!();
    if !have_pinned_gh("journey J1") {
        return;
    }
    let j = GhRoute::new();
    // The CI the repo runs: green on the chat's branch, red on another, each scripted in time.
    j.fake.ci().on_push(
        "feature/a/b",
        Plan::new("ci").queued_for(secs(5)).job(
            Job::new("build", Conclusion::Success)
                .step("cargo build")
                .takes(secs(30)),
        ),
    );
    j.fake.ci().on_push(
        "ci/red",
        Plan::new("red").job(
            Job::new("test", Conclusion::Failure)
                .step("cargo test")
                .takes(secs(30))
                .log("running 1 test\ntest j1_marker ... FAILED\n"),
        ),
    );
    // The chat's branch, pushed and recorded as its own; its name holds a `/` (#8621).
    let first = j.fake.push_from_elsewhere("feature/a/b", "a.txt", "a\n");
    j.own("feature/a/b", &first);

    // 1. `gh auth status` reads as signed in (#7544).
    let ran = j.gh(&["auth", "status"]);
    assert!(
        ran.ok && ran.said().contains("Logged in to github.localhost"),
        "step 1: gh auth status:\n{}",
        ran.said()
    );

    // 2. `gh pr create --draft`, then `pr edit --body-file --title` through GraphQL
    // `updatePullRequest` (#8677), then `pr ready` (#8023).
    j.gh_ok(
        "step 2, pr create",
        &[
            "pr",
            "create",
            "-R",
            REPO,
            "--draft",
            "--head",
            "feature/a/b",
            "--base",
            "main",
            "--title",
            "J1 first",
            "--body",
            "first body",
        ],
    );
    let pr = j.read("pulls/1");
    assert_eq!(pr["draft"], true, "step 2: a draft: {pr}");
    assert_eq!(pr["head"]["ref"], "feature/a/b", "step 2: {pr}");
    let body = j.dir.path().join("body.md");
    std::fs::write(&body, "the body, edited\n").unwrap();
    j.gh_ok(
        "step 2, pr edit",
        &[
            "pr",
            "edit",
            "1",
            "-R",
            REPO,
            "--body-file",
            &body.display().to_string(),
            "--title",
            "J1 edited",
        ],
    );
    assert!(
        j.forge_was_sent("updatePullRequest"),
        "step 2: gh pr edit went by GraphQL updatePullRequest"
    );
    let pr = j.read("pulls/1");
    assert_eq!(pr["title"], "J1 edited", "step 2: {pr}");
    assert_eq!(text(&pr["body"]).trim(), "the body, edited", "step 2: {pr}");
    j.gh_ok("step 2, pr ready", &["pr", "ready", "1", "-R", REPO]);
    assert_eq!(
        j.read("pulls/1")["draft"],
        false,
        "step 2: ready for review"
    );

    // 3. `gh pr update-branch` (#7485) after `main` moves in the fake.
    let main = j.fake.push_from_elsewhere("main", "m.txt", "m\n");
    j.gh_ok("step 3", &["pr", "update-branch", "1", "-R", REPO]);
    let head = j.fake.tip("feature/a/b").expect("the head");
    assert_ne!(head, first, "step 3: the forge moved the head");
    let compare = j.read(&format!("compare/{main}...{head}"));
    assert_eq!(
        compare["behind_by"], 0,
        "step 3: the head holds main's new commit: {compare}"
    );

    // 4. `gh pr view --json …` (its first read sees `mergeable` unknown), `gh pr checks` with no
    // checks, then pending, then green on the fake's clock, and `gh pr list --author @me` (#7680)
    // and `--search` (#8619).
    let tip = j.fake.push_from_elsewhere("feature/a/b", "b.txt", "b\n");
    j.own("feature/a/b", &tip);
    let view = j
        .gh_ok(
            "step 4, pr view",
            &[
                "pr",
                "view",
                "1",
                "-R",
                REPO,
                "--json",
                "state,headRefOid,mergeable,statusCheckRollup",
            ],
        )
        .json();
    assert_eq!(view["state"], "OPEN", "step 4: {view}");
    assert_eq!(view["headRefOid"], tip.as_str(), "step 4: {view}");
    assert_eq!(
        view["mergeable"], "UNKNOWN",
        "step 4: the first read: {view}"
    );
    let ran = j.gh(&["pr", "checks", "1", "-R", REPO]);
    assert!(
        !ran.ok
            && ran.said().contains("no checks reported")
            && !ran.said().contains("purlis refused"),
        "step 4: no checks yet:\n{}",
        ran.said()
    );
    j.fake.clock().advance(secs(1));
    let ran = j.gh(&["pr", "checks", "1", "-R", REPO]);
    assert!(
        ran.code == Some(8) && !ran.said().contains("purlis refused"),
        "step 4: pending is exit 8:\n{}",
        ran.said()
    );
    j.fake.clock().advance(secs(60));
    let ran = j.gh_ok("step 4, checks green", &["pr", "checks", "1", "-R", REPO]);
    assert!(ran.out.contains("build"), "step 4: {}", ran.said());
    let view = j
        .gh_ok(
            "step 4, pr view again",
            &[
                "pr",
                "view",
                "1",
                "-R",
                REPO,
                "--json",
                "mergeable,statusCheckRollup",
            ],
        )
        .json();
    assert_eq!(view["mergeable"], "MERGEABLE", "step 4: computed: {view}");
    assert_eq!(
        view["statusCheckRollup"][0]["conclusion"], "SUCCESS",
        "step 4: {view}"
    );
    for (what, args) in [
        (
            "--author @me",
            vec![
                "pr", "list", "-R", REPO, "--author", "@me", "--json", "number",
            ],
        ),
        (
            "--search",
            vec![
                "pr", "list", "-R", REPO, "--search", "edited", "--json", "number",
            ],
        ),
    ] {
        let listed = j.gh_ok(&format!("step 4, pr list {what}"), &args).json();
        assert!(
            listed
                .as_array()
                .is_some_and(|l| l.iter().any(|p| p["number"] == 1)),
            "step 4: pr list {what} finds the chat's pull request: {listed}"
        );
    }

    // 5. `gh issue view --json`, `gh issue list --search`, `gh search issues repo:…` (#8618,
    // #8622), why a pull request left the merge queue (#8624), and sub-issue and `blocked_by`
    // POSTs (#8022). The reason is read by GraphQL's `timelineItems`: REST's `issues/{n}/timeline`
    // carries other repos' titles and stays refused (ADR 0128, amended 2026-12-02).
    for title in ["J1 parent", "J1 child", "J1 blocker"] {
        j.gh_ok(
            "step 5, issue create",
            &[
                "issue",
                "create",
                "-R",
                REPO,
                "--title",
                title,
                "--body",
                "filed by J1",
            ],
        );
    }
    let (parent, child, blocker) = (2, 3, 4);
    let issue = j
        .gh_ok(
            "step 5, issue view",
            &[
                "issue",
                "view",
                &parent.to_string(),
                "-R",
                REPO,
                "--json",
                "title,body,state",
            ],
        )
        .json();
    assert_eq!(issue["title"], "J1 parent", "step 5: {issue}");
    assert_eq!(issue["state"], "OPEN", "step 5: {issue}");
    let listed = j
        .gh_ok(
            "step 5, issue list --search",
            &[
                "issue", "list", "-R", REPO, "--search", "blocker", "--json", "number",
            ],
        )
        .json();
    assert_eq!(listed[0]["number"], blocker, "step 5: {listed}");
    let found = j
        .gh_ok(
            "step 5, search issues",
            &[
                "search", "issues", "--repo", "acme/app", "child", "--json", "number",
            ],
        )
        .json();
    assert!(
        found
            .as_array()
            .is_some_and(|l| l.iter().any(|i| i["number"] == child)),
        "step 5: gh search issues finds the child: {found}"
    );
    let before = j.refusals();
    let ran = j.gh(&["api", &format!("repos/acme/app/issues/{parent}/timeline")]);
    assert!(
        !ran.ok
            && j.refusals() > before
            && ran.said().contains("purlis doesn't carry this request"),
        "step 5: the REST timeline was not refused:\n{}",
        ran.said()
    );
    assert!(
        !j.forge_was_sent("/timeline"),
        "step 5: a refused timeline read reached the forge"
    );
    // The person queues the pull request and takes it out again. The queue is then lifted from
    // `main`, so steps 7 and 8 meet the repo as it was.
    let queue = j.fake.merge_queue();
    queue.require("main");
    queue.enqueue(1).expect("the pull request is queued");
    queue.dequeue(1).expect("the pull request is taken out");
    queue.lift("main");
    let items = j
        .gh_ok(
            "step 5, why the pull request left the merge queue",
            &[
                "api", "graphql", "-F", "owner=acme", "-F", "name=app", "-f",
                "query=query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { \
                 pullRequest(number: 1) { timelineItems(last: 5, itemTypes: [REMOVED_FROM_MERGE_QUEUE_EVENT]) { \
                 nodes { ... on RemovedFromMergeQueueEvent { reason createdAt actor { login } } } } } } }",
            ],
        )
        .json();
    let removed = &items["data"]["repository"]["pullRequest"]["timelineItems"]["nodes"];
    assert_eq!(
        removed[0]["reason"], "REMOVED_BY_USER",
        "step 5: why it left the queue: {items}"
    );
    let child_id = j.read(&format!("issues/{child}"))["id"].clone();
    let blocker_id = j.read(&format!("issues/{blocker}"))["id"].clone();
    j.gh_ok(
        "step 5, sub-issue",
        &[
            "api",
            "-X",
            "POST",
            &format!("repos/acme/app/issues/{parent}/sub_issues"),
            "-F",
            &format!("sub_issue_id={child_id}"),
        ],
    );
    let subs = j.read(&format!("issues/{parent}/sub_issues"));
    assert_eq!(
        subs[0]["number"], child,
        "step 5: the sub-issue is added: {subs}"
    );
    j.gh_ok(
        "step 5, blocked_by",
        &[
            "api",
            "-X",
            "POST",
            &format!("repos/acme/app/issues/{parent}/dependencies/blocked_by"),
            "-F",
            &format!("issue_id={blocker_id}"),
        ],
    );
    let blocked = j.read(&format!("issues/{parent}/dependencies/blocked_by"));
    assert_eq!(
        blocked[0]["number"], blocker,
        "step 5: blocked by the blocker: {blocked}"
    );

    // 6. `gh run view --json jobs`, which follows an absolute `jobs_url` on the forge's real host
    // name (#7679); `gh run view --log-failed --job`; and `gh api …/actions/jobs/{id}/logs`,
    // which follows the 302.
    let red = j.fake.push_from_elsewhere("ci/red", "r.txt", "r\n");
    j.fake.clock().advance(secs(120));
    let runs = j.read(&format!("actions/runs?head_sha={red}"));
    let run = runs["workflow_runs"][0]["id"].clone();
    assert_eq!(
        runs["workflow_runs"][0]["conclusion"], "failure",
        "step 6: {runs}"
    );
    let jobs = j
        .gh_ok(
            "step 6, run view --json jobs",
            &["run", "view", &text(&run), "-R", REPO, "--json", "jobs"],
        )
        .json();
    let job = jobs["jobs"][0]["databaseId"].clone();
    assert_eq!(jobs["jobs"][0]["name"], "test", "step 6: {jobs}");
    assert_eq!(jobs["jobs"][0]["conclusion"], "failure", "step 6: {jobs}");
    let log = j.gh_ok(
        "step 6, run view --log-failed",
        &[
            "run",
            "view",
            "-R",
            REPO,
            "--log-failed",
            "--job",
            &text(&job),
        ],
    );
    assert!(
        log.out.contains("j1_marker ... FAILED"),
        "step 6: {}",
        log.said()
    );
    let log = j.gh_ok(
        "step 6, job logs",
        &[
            "api",
            &format!("repos/acme/app/actions/jobs/{}/logs", text(&job)),
        ],
    );
    assert!(
        log.out.contains("j1_marker ... FAILED"),
        "step 6: {}",
        log.said()
    );

    // 7. `gh api …/compare/main...feature/a/b` (#8621) and the GraphQL `repository.mergeQueue`
    // read (#8569).
    let compare = j
        .gh_ok(
            "step 7, compare",
            &["api", "repos/acme/app/compare/main...feature/a/b"],
        )
        .json();
    assert_eq!(compare["behind_by"], 0, "step 7: {compare}");
    assert!(
        compare["files"]
            .as_array()
            .is_some_and(|f| f.iter().any(|f| f["filename"] == "b.txt")),
        "step 7: the compare names the branch's own file: {compare}"
    );
    let queue = j
        .gh_ok(
            "step 7, merge queue",
            &[
                "api", "graphql", "-F", "owner=acme", "-F", "name=app", "-f",
                "query=query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { \
                 mergeQueue(branch: \"main\") { entries(first: 20) { nodes { position state \
                 pullRequest { number } } } } } }",
            ],
        )
        .json();
    assert!(
        queue["data"]["repository"]["mergeQueue"]["entries"]["nodes"].is_array(),
        "step 7: the queue is read: {queue}"
    );
    // #8569's own query, as the chat wrote it: `commit` straight under the `commits`
    // connection is no field the proxy carries, and it says so; it never calls the chat's own
    // repo another repo's. Written with `nodes`, the same read is carried.
    let pull = "pullRequest(number: 1) { mergeQueueEntry { state position } mergeable \
                commits(last: 1) { COMMIT } }";
    let read = |commits: &str| {
        let q = format!(
            "query={{ repository(owner: \"acme\", name: \"app\") {{ {} }} }}",
            pull.replace("COMMIT", commits)
        );
        j.gh(&["api", "graphql", "-f", &q])
    };
    let miswritten = read("commit { statusCheckRollup { state } }");
    assert!(
        !miswritten.ok
            && miswritten.said().contains("GraphqlFieldNotCarried")
            && !miswritten.said().contains("GraphqlOtherRepo"),
        "step 7: a field the proxy does not carry is named as such, never as another repo:\n{}",
        miswritten.said()
    );
    let before = j.refusals();
    let written = read("nodes { commit { statusCheckRollup { state } } }");
    assert!(
        written.ok && j.refusals() == before && !written.said().contains("purlis refused"),
        "step 7: the pull request's queue entry and checks are read on the chat's repo:\n{}",
        written.said()
    );
    let pull = &written.json()["data"]["repository"]["pullRequest"];
    assert_eq!(
        pull["mergeQueueEntry"],
        Value::Null,
        "step 7: not queued: {pull}"
    );
    assert_eq!(pull["mergeable"], "MERGEABLE", "step 7: {pull}");
    assert_eq!(
        pull["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"], "SUCCESS",
        "step 7: the head's checks, green since step 4: {pull}"
    );

    // 8. Negatives. `gh pr merge` is held as a merge Ask, not forwarded and not refused flat
    // (#8678). It is held by the proxy's default merge stance, `HoldMerges`, which holds every
    // merge, not by the app's `PolicyMergeStance` (see `gh_route`'s table); a ref write through the API is refused with the pointer to `purlis worktree push`;
    // another owner's repo and an unrecorded repo get the same refusal, echoing nothing the chat
    // chose. A merge that does not pin the head it lands is held too, but nobody is asked and the
    // chat is told to pin it (ADR 0128, amended 2026-12-05, #9070).
    let ran = j.gh(&["pr", "merge", "1", "-R", REPO, "--merge"]);
    assert!(
        !ran.ok
            && ran.said().contains("purlis holds")
            && ran.said().contains("--match-head-commit"),
        "step 8: an unpinned merge is held and told to pin its head:\n{}",
        ran.said()
    );
    assert!(
        j.asks.asked().is_empty(),
        "step 8: nobody is asked about an unpinned merge: {:?}",
        j.asks.asked()
    );
    let ran = j.gh(&[
        "pr",
        "merge",
        "1",
        "-R",
        REPO,
        "--merge",
        "--match-head-commit",
        &tip,
    ]);
    assert!(!ran.ok, "step 8: gh pr merge went through:\n{}", ran.said());
    assert!(
        ran.said().contains("purlis holds") && !ran.said().contains("purlis refused"),
        "step 8: the merge is held, not refused:\n{}",
        ran.said()
    );
    let asked = j.asks.asked();
    assert_eq!(asked.len(), 1, "step 8: one Ask raised: {asked:?}");
    assert!(
        format!("{:?}", asked[0]).contains("acme/app"),
        "step 8: the Ask names the pull request's repo: {asked:?}"
    );
    assert!(
        format!("{:?}", asked[0]).contains(&tip),
        "step 8: the Ask carries the head the chat pinned: {asked:?}"
    );
    assert!(
        !j.forge_was_sent("mergePullRequest"),
        "step 8: the merge reached the forge"
    );
    assert_eq!(j.read("pulls/1")["state"], "open", "step 8: still open");
    let before = j.refusals();
    let ran = j.gh(&[
        "api",
        "-X",
        "PATCH",
        "repos/acme/app/git/refs/heads/feature/a/b",
        "-f",
        &format!("sha={main}"),
        "-F",
        "force=true",
    ]);
    assert!(
        !ran.ok && j.refusals() > before,
        "step 8: a ref write by the API was not refused:\n{}",
        ran.said()
    );
    // The refusal does not yet point to `purlis worktree push`, as §6.3 asks: #9035 adds the
    // pointer and turns this check on.
    assert!(
        ran.said().contains("purlis") && !ran.said().contains(TOKEN),
        "step 8: the refusal is purlis's:\n{}",
        ran.said()
    );
    assert_eq!(
        j.fake.tip("feature/a/b").as_deref(),
        Some(tip.as_str()),
        "step 8: the branch moved"
    );
    let other = j.gh(&["api", "repos/zz-other-owner/app"]);
    let unrecorded = j.gh(&["api", "repos/acme/zz-unrecorded"]);
    for (what, ran) in [
        ("another owner's repo", &other),
        ("an unrecorded repo", &unrecorded),
    ] {
        assert!(!ran.ok, "step 8: {what} was read:\n{}", ran.said());
        assert!(
            !ran.said().contains("zz-"),
            "step 8: the refusal of {what} echoes what the chat chose:\n{}",
            ran.said()
        );
    }
    assert_eq!(
        other.said(),
        unrecorded.said(),
        "step 8: another owner's repo and an unrecorded repo get the same refusal"
    );
    assert!(
        !j.forge_was_sent("zz-"),
        "step 8: a refused read reached the forge"
    );

    // 9. Throughout: the forge saw only the person's token, never the sentinel, and was asked
    // nothing it has no answer for.
    j.assert_what_the_forge_saw("step 9");
}
