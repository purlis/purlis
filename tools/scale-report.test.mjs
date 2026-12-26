// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The nightly scale run's report: each budget of #5486 against what the run measured, and what
// that does to the one `scale-regression` issue. Run with `node --test tools/`.
import assert from "node:assert/strict";
import { test } from "node:test";

import {
  bodyFor,
  decide,
  ISSUE_TITLE,
  keepIssue,
  lastPassIn,
  parseArgv,
  parseRows,
  summary,
  verdicts,
} from "./scale-report.mjs";

const ms = (budget, os, samples) => ({ budget, os, samples });

/** A run in which every budgeted measurement was taken on both systems. */
const everyBudget = (hookMs) => [
  ms("hook", "macos", [hookMs, 20, 21]),
  ms("hook", "linux", [10, 11, 12]),
  ms("recall", "macos", [40]),
  ms("recall", "linux", [40]),
  ms("recall-all", "macos", [60]),
  ms("recall-all", "linux", [60]),
  ms("watcher-setup", "macos", [400]),
  ms("watcher-setup", "linux", [3000]),
  ms("index-rebuild", "macos", [30_000]),
  ms("index-rebuild", "linux", [30_000]),
];

const of = (found, budget, os) => found.find((v) => v.budget === budget && v.os === os);

test("a budget is held to the p95 of its samples, and met at the budget itself", () => {
  // Twenty samples: the p95 by nearest rank is the 19th smallest.
  const samples = [...Array.from({ length: 18 }, () => 10), 50, 400];
  const found = verdicts([ms("hook", "linux", samples)]);
  assert.equal(of(found, "hook", "linux").value, 50);
  assert.equal(of(found, "hook", "linux").status, "met");
});

test("a p95 over its budget is a miss, on the system it was measured on only", () => {
  const found = verdicts(everyBudget(1800));
  assert.equal(of(found, "hook", "macos").status, "missed");
  assert.equal(of(found, "hook", "macos").value, 1800);
  assert.equal(of(found, "hook", "linux").status, "met");
});

test("the watcher's one-second budget is macOS's, and Linux's setup is reported against none", () => {
  const found = verdicts(everyBudget(20));
  assert.equal(of(found, "watcher-setup", "macos").status, "met");
  assert.equal(of(found, "watcher-setup", "linux").status, "reported");
});

test("what has no budget is reported, never met or missed", () => {
  const found = verdicts([ms("sidebar", "linux", [9000]), { budget: "idle-cpu", os: "linux", value: 85 }]);
  assert.equal(of(found, "sidebar", "linux").status, "reported");
  assert.equal(of(found, "idle-cpu", "linux").status, "reported");
  assert.equal(of(found, "idle-cpu", "linux").value, 85);
});

test("a budget whose subject is not built yet is pending, on every system", () => {
  const found = verdicts([]);
  for (const os of ["macos", "linux"]) {
    assert.equal(of(found, "project-search", os).status, "pending");
  }
});

test("a full index rebuild is held to its budget now that the index is built (#5486)", () => {
  const found = verdicts([ms("index-rebuild", "linux", [30_000]), ms("index-rebuild", "macos", [95_000])]);
  assert.equal(of(found, "index-rebuild", "linux").status, "met");
  assert.equal(of(found, "index-rebuild", "macos").status, "missed");
});

test("a budget that should have been measured and was not is said to be not measured", () => {
  const found = verdicts([ms("hook", "linux", [10])]);
  assert.equal(of(found, "hook", "macos").status, "not measured");
  assert.equal(of(found, "recall", "linux").status, "not measured");
});

test("a miss opens the issue when there is none, and reopens a closed one", () => {
  const missed = verdicts(everyBudget(1800));
  assert.deepEqual(decide(missed, undefined), { action: "open" });
  assert.deepEqual(decide(missed, { number: 7, state: "closed" }), { action: "open", number: 7 });
});

test("a miss with the issue already open updates it", () => {
  assert.deepEqual(decide(verdicts(everyBudget(1800)), { number: 7, state: "open" }), {
    action: "update",
    number: 7,
  });
});

test("a pass closes an open issue, and leaves a closed or absent one alone", () => {
  const passed = verdicts(everyBudget(20));
  assert.deepEqual(decide(passed, { number: 7, state: "open" }), { action: "close", number: 7 });
  assert.deepEqual(decide(passed, { number: 7, state: "closed" }), { action: "none" });
  assert.deepEqual(decide(passed, undefined), { action: "none" });
});

test("a run that measured too little to say is neither a miss nor a pass, and touches no issue", () => {
  const broken = verdicts([ms("hook", "linux", [10])]);
  assert.deepEqual(decide(broken, { number: 7, state: "open" }), { action: "none" });
  assert.deepEqual(decide(broken, undefined), { action: "none" });
});

test("a miss is a miss even where another budget went unmeasured", () => {
  const found = verdicts([ms("hook", "linux", [900])]);
  assert.deepEqual(decide(found, undefined), { action: "open" });
});

test("the last pass is kept in the issue's body and read back from it", () => {
  const body = bodyFor({
    report: "## Scale run\n",
    head: "abc1234def",
    lastPass: "0123456789abcdef",
    commits: [{ sha: "abc1234def5678", subject: "Make the hook slow (#9)" }],
  });
  assert.equal(lastPassIn(body), "0123456789abcdef");
  assert.match(body, /abc1234 Make the hook slow \(#9\)/);
  assert.equal(lastPassIn("an issue written by a person"), undefined);
});

test("with no pass recorded the body says so instead of listing commits", () => {
  const body = bodyFor({ report: "", head: "abc", lastPass: undefined, commits: [] });
  assert.match(body, /no pass recorded yet/);
  assert.equal(lastPassIn(body), undefined);
});

test("the summary names every budget, its value against its budget and its status", () => {
  const text = summary(verdicts(everyBudget(1800)), { head: "abc1234" });
  assert.match(text, /\| SessionStart hook \| macOS \| p95 1800 ms \| ≤ 50 ms \| missed \|/);
  assert.match(text, /\| Project search \| Linux \| — \| < 100 ms \| pending \(#5498\) \|/);
});

test("rows are read one JSON object a line, blank lines skipped", () => {
  assert.deepEqual(parseRows('{"budget":"hook","os":"linux","samples":[1]}\n\n'), [ms("hook", "linux", [1])]);
});

test("the report's arguments are its row files, with --issue and --only <system> anywhere among them", () => {
  assert.deepEqual(parseArgv(["--only", "linux", "a.jsonl", "--issue", "b.jsonl"]), {
    files: ["a.jsonl", "b.jsonl"],
    issue: true,
    only: "linux",
  });
  assert.deepEqual(parseArgv(["a.jsonl"]), { files: ["a.jsonl"], issue: false, only: undefined });
  assert.throws(() => parseArgv(["--only", "windows"]), /--only takes macos or linux/);
});

test("a report of one system holds that system's verdicts alone", () => {
  const found = verdicts(everyBudget(20), { only: "linux" });
  assert.ok(found.length > 0);
  assert.ok(found.every((v) => v.os === "linux"));
});

test("chat events are reported with what they carried, batched beside unbatched", () => {
  const text = summary(
    verdicts([
      { budget: "chat-events", os: "linux", value: 9.8, tellingsPerSecond: 80, chats: 10 },
      { budget: "chat-events-unbatched", os: "linux", value: 78.4, tellingsPerSecond: 80, chats: 10 },
    ]),
  );
  assert.match(text, /\| Chat events reaching the window, batched \| Linux \| mean 9.80\/s, 80\/s told by 10 chats \| none \| reported \|/);
  assert.match(text, /\| Chat events reaching the window, unbatched \| Linux \| mean 78\/s, 80\/s told by 10 chats \| none \| reported \|/);
});

const HEAD = "abc1234def5678";
const LAST_PASS = "0123456789abcdef";

/**
 * A stand-in for the GitHub API the report calls, in place of `fetch` for one test: it holds the
 * repository's `labels` and at most one `issue`, and answers a label that is not there with 404,
 * as GitHub does. `comments` are those made during the test, `writes` every request that changed
 * something.
 */
function github(t, { labels = [], issue } = {}) {
  const held = { labels: [...labels], issue: issue && { ...issue }, comments: [], writes: [] };
  const answer = (status, body) => new Response(JSON.stringify(body), { status });
  t.mock.method(globalThis, "fetch", async (url, { method, body }) => {
    const { pathname, searchParams: query } = new URL(url);
    const path = pathname.split("/repos/o/r")[1];
    const sent = body && JSON.parse(body);
    const asked = `${method} ${path}`;
    if (method !== "GET") held.writes.push(asked);
    switch (asked) {
      case "GET /issues":
        // GitHub lists open issues alone unless it is asked for `state=all`.
        return answer(
          200,
          [held.issue].filter(
            (i) => i && query.get("labels") === "scale-regression" && (query.get("state") === "all" || i.state === "open"),
          ),
        );
      case "GET /labels/scale-regression":
        return held.labels.includes("scale-regression")
          ? answer(200, { name: "scale-regression" })
          : answer(404, { message: "Not Found" });
      case "POST /labels":
        held.labels.push(sent.name);
        return answer(201, sent);
      case "POST /issues":
        held.issue = { number: 7, state: "open", ...sent };
        return answer(201, held.issue);
      case "PATCH /issues/7":
        Object.assign(held.issue, sent);
        return answer(200, held.issue);
      case "POST /issues/7/comments":
        held.comments.push(sent.body);
        return answer(201, sent);
      case `GET /compare/${LAST_PASS}...${HEAD}`:
        return answer(200, { commits: [{ sha: HEAD, commit: { message: "Make the hook slow (#9)\n\nWhy." } }] });
      default:
        throw new Error(`the test's GitHub was asked ${asked}`);
    }
  });
  return held;
}

/** Keeps the issue for one night's rows, as the report job does. */
function keep(rows) {
  const found = verdicts(rows);
  return keepIssue(found, summary(found, { head: HEAD }), { repo: "o/r", head: HEAD, token: "t" });
}

test("the first miss makes the label that is not there yet, and opens the issue with it", async (t) => {
  const hub = github(t);
  assert.deepEqual(await keep(everyBudget(1800)), { action: "open", number: 7 });
  assert.deepEqual(hub.labels, ["scale-regression"]);
  assert.equal(hub.issue.title, "Scale run: a budget is missed");
  assert.deepEqual(hub.issue.labels, ["scale-regression"]);
  assert.match(hub.issue.body, /\| SessionStart hook \| macOS \| p95 1800 ms \| ≤ 50 ms \| missed \|/);
});

/** The one issue as an earlier night left it. */
const issueLeft = (state) => ({
  number: 7,
  title: ISSUE_TITLE,
  state,
  body: bodyFor({ report: "an earlier night", head: "fedcba9876", lastPass: LAST_PASS, commits: [] }),
});

test("a later miss rewrites the open issue's body, and adds no comment", async (t) => {
  const hub = github(t, { labels: ["scale-regression"], issue: issueLeft("open") });
  assert.deepEqual(await keep(everyBudget(1800)), { action: "update", number: 7 });
  assert.deepEqual(hub.writes, ["PATCH /issues/7"]);
  assert.equal(hub.issue.state, "open");
  assert.match(hub.issue.body, /p95 1800 ms/);
  assert.match(hub.issue.body, /abc1234 Make the hook slow \(#9\)/);
  assert.equal(lastPassIn(hub.issue.body), LAST_PASS);
});

test("a miss after a pass reopens the issue, and says so in one comment", async (t) => {
  const hub = github(t, { labels: ["scale-regression"], issue: issueLeft("closed") });
  assert.deepEqual(await keep(everyBudget(1800)), { action: "open", number: 7 });
  assert.deepEqual(hub.writes, ["PATCH /issues/7", "POST /issues/7/comments"]);
  assert.equal(hub.issue.state, "open");
  assert.match(hub.issue.body, /p95 1800 ms/);
  assert.deepEqual(hub.comments, ["1 budget missed. At abc1234def5678."]);
});

test("a night that meets every budget closes the issue, and keeps its commit as the last pass", async (t) => {
  const hub = github(t, { labels: ["scale-regression"], issue: issueLeft("open") });
  assert.deepEqual(await keep(everyBudget(20)), { action: "close", number: 7 });
  assert.equal(hub.issue.state, "closed");
  assert.equal(lastPassIn(hub.issue.body), HEAD);
  assert.deepEqual(hub.comments, ["Every budget met at abc1234def5678: closed by the scale run."]);
});

/** A night on which Linux measured nothing. */
const macosOnly = (hookMs) => everyBudget(hookMs).filter((row) => row.os === "macos");

test("a night where one system measured nothing and the other met its budgets leaves the issue as it is", async (t) => {
  const left = issueLeft("open");
  const hub = github(t, { labels: ["scale-regression"], issue: left });
  assert.deepEqual(await keep(macosOnly(20)), { action: "none" });
  assert.deepEqual(hub.writes, []);
  assert.deepEqual(hub.issue, left);
});

test("a miss on a night where the other system measured nothing opens the issue, naming what is missing", async (t) => {
  const hub = github(t);
  assert.deepEqual(await keep(macosOnly(1800)), { action: "open", number: 7 });
  const headline =
    "1 budget missed. 4 budgets not measured: SessionStart hook (Linux); `recall`, in one workspace (Linux); " +
    "`recall --all-workspaces` (Linux); Full index rebuild (Linux).";
  assert.ok(hub.issue.body.includes(`**${headline}**`), hub.issue.body);
  assert.deepEqual(hub.comments, [`${headline} At abc1234def5678.`]);
});

test("the summary says no budget was missed only when every held budget was measured", () => {
  assert.match(summary(verdicts(everyBudget(20))), /^\*\*No budget missed\.\*\*$/m);
  const text = summary(verdicts(everyBudget(20).filter((row) => row.budget !== "hook" || row.os !== "macos")));
  assert.doesNotMatch(text, /No budget missed/);
  assert.match(text, /^\*\*1 budget not measured: SessionStart hook \(macOS\)\.\*\*$/m);
});

test("with no rows at all the summary names every held budget as not measured", () => {
  const text = summary(verdicts([]));
  assert.doesNotMatch(text, /No budget missed/);
  assert.match(text, /^\*\*9 budgets not measured: SessionStart hook \(macOS\); .*Watcher setup \(macOS\)\.\*\*$/m);
});

test("chat events nobody measured are shown as not measured, on each system", () => {
  const text = summary(verdicts(everyBudget(20)));
  for (const system of ["macOS", "Linux"]) {
    for (const how of ["batched", "unbatched"]) {
      assert.ok(text.includes(`| Chat events reaching the window, ${how} | ${system} | — | none | not measured |`), text);
    }
  }
});

test("chat events nobody measured hold no budget, so they keep no issue open", () => {
  assert.deepEqual(decide(verdicts(everyBudget(20)), { number: 7, state: "open" }), { action: "close", number: 7 });
});
