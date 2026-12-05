// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// What may run on a push to main (#4471): `ci.yml` itself is read at the end of this file, so a
// new job that could stop landing and releases fails `web (types, lint, format, test)`.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import {
  LISTED,
  NIGHTLY_CACHES,
  ON_PUSH,
  QUEUE_GATES,
  REQUIRED_CHECKS,
  REQUIRED_ELSEWHERE,
  evaluate,
  jobsOf,
  nameMatches,
  onPush,
  queueChecks,
  queueVerdict,
  queueVerdictMain,
  requiredDrift,
  sortJobs,
} from "./ci-push-jobs.mjs";

const SCRIPT = fileURLToPath(new URL("./ci-push-jobs.mjs", import.meta.url));
const CI = fileURLToPath(new URL("../.github/workflows/ci.yml", import.meta.url));

/** A workflow of the jobs `body` writes, each already indented as `jobs:` holds it. */
const workflow = (body) => `name: ci\non:\n  push:\njobs:\n${body}`;

const gate = `  gate:
    name: the gate
    needs: [unit]
    if: \${{ !cancelled() }}
    runs-on: ubuntu-24.04
    steps:
      - run: test "\${{ needs.unit.result }}" = success
`;
const unit = `  unit:
    name: unit tests
    runs-on: ubuntu-24.04
    steps:
      - run: true
`;

const sort = (body, listed = {}) => sortJobs(workflow(body), { required: ["the gate"], listed });
const refusedIds = (body, listed) => sort(body, listed).refused.map((job) => job.id);

test("an expression is read as a push to main reads it, and what it cannot know stays unknown", () => {
  assert.equal(evaluate("github.event_name == 'push'"), true);
  assert.equal(evaluate("github.event_name == 'schedule'"), false);
  assert.equal(evaluate("github.event_name != 'pull_request' || needs.changes.outputs.a != 'false'"), true);
  assert.equal(evaluate("github.event_name == 'push' && github.ref == 'refs/heads/main'"), true);
  assert.equal(evaluate("!cancelled() && github.event_name != 'schedule'"), true);
  assert.equal(
    evaluate(
      "!cancelled() && (github.event_name == 'pull_request' || github.event_name == 'merge_group') && needs.a.outputs.b != 'false'",
    ),
    false,
  );
  assert.equal(evaluate("${{ github.event_name == 'push' }}"), true);
  assert.equal(evaluate("needs.changes.outputs.rust != 'false'"), undefined);
  assert.equal(evaluate("contains(github.ref, 'main')"), undefined);
  assert.equal(evaluate("matrix.evidence"), undefined);
  // Unknown never turns into false: only a known false can take a job off a push.
  assert.equal(evaluate("!matrix.evidence"), undefined);
  assert.equal(evaluate("matrix.a || github.event_name == 'push'"), true);
  assert.equal(evaluate("matrix.a && github.event_name == 'schedule'"), false);
  assert.equal(evaluate("this is ( not an expression"), undefined);
});

test("whether a job runs on a push is its `if:`, and a job with none does", () => {
  assert.equal(onPush({ if: undefined }), true);
  assert.equal(onPush({ if: "github.event_name == 'schedule'" }), false);
  assert.equal(onPush({ if: "${{ !cancelled() && needs.changes.outputs.rust != 'false' }}" }), true);
});

test("jobs are read with their name, what they need, their `if:` and their job-level continue-on-error", () => {
  const [one, two, three] = jobsOf(
    workflow(`  # a comment
  one:
    name: "first"
    needs: changes
    if: github.event_name == 'push'
    continue-on-error: true
    runs-on: x
    steps:
      # needs.nothing.result is a comment
      - run: echo \${{ needs.changes.result }}
        continue-on-error: false
  two:
    needs: [a, b]
    if: >-
      github.event_name == 'push' &&
      needs.a.result == 'success'
    steps:
      - run: true
        continue-on-error: true
  three:
    needs:
      - a
      - b
`),
  );
  assert.deepEqual(
    [one.id, one.name, one.needs, one.if, one.continueOnError],
    ["one", "first", ["changes"], "github.event_name == 'push'", "true"],
  );
  assert.deepEqual(one.reads, ["changes"]);
  assert.deepEqual(two.needs, ["a", "b"]);
  assert.equal(two.if, "github.event_name == 'push' && needs.a.result == 'success'");
  assert.equal(two.continueOnError, undefined, "a step's continue-on-error is not the job's");
  assert.deepEqual(three.needs, ["a", "b"]);
});

test("a workflow with no jobs to read is refused rather than passed", () => {
  assert.throws(() => jobsOf("name: ci\n"), /no jobs/);
});

test("a job that runs on push and nothing requires is refused, and told what to choose", () => {
  const { refused } = sort(gate + unit + "  extra:\n    runs-on: x\n");
  assert.deepEqual(
    refused.map((job) => job.id),
    ["extra"],
  );
  for (const word of ["land.mjs", "release.yml", "required", "continue-on-error", "LISTED"]) {
    assert.ok(refused[0].why.includes(word), `${word} in: ${refused[0].why}`);
  }
});

test("a job a required job reads the result of passes, however far behind it", () => {
  assert.deepEqual(refusedIds(gate + unit), []);
  const far = `  part:
    runs-on: x
  unit:
    needs: part
    steps:
      - run: test "\${{ needs.part.result }}" = success
`;
  assert.deepEqual(refusedIds(gate + far), []);
});

test("needing a job is not reaching it: a required job that only needs it passes when it fails", () => {
  // With `!cancelled()` the gate runs and passes. With no `if:` it is skipped, and a skipped
  // required check counts as passing (`rust-checks` in ci.yml says so).
  const blind = `  gate:
    name: the gate
    needs: [unit]
    if: \${{ !cancelled() }}
    steps:
      - run: true
`;
  const skipped = `  gate:
    name: the gate
    needs: [unit]
    steps:
      - run: true
`;
  assert.deepEqual(refusedIds(blind + unit), ["unit"]);
  assert.deepEqual(refusedIds(skipped + unit), ["unit"]);
  const reader = `  gate:
    name: the gate
    needs: [unit]
    if: \${{ !cancelled() && !contains(needs.*.result, 'failure') }}
    steps:
      - run: true
`;
  assert.deepEqual(refusedIds(reader + unit), []);
});

test("a job behind a job nothing requires is not reached through it", () => {
  const behind = `  loose:
    needs: unit
    steps:
      - run: test "\${{ needs.unit.result }}" = success
`;
  assert.deepEqual(refusedIds(gate.replace("the gate", "not required") + unit + behind), [
    "gate",
    "unit",
    "loose",
    "the gate",
  ]);
});

test("evidence passes only when continue-on-error is true on a push", () => {
  const job = (value) => `  extra:\n    continue-on-error: ${value}\n    runs-on: x\n`;
  assert.deepEqual(refusedIds(gate + unit + job("true")), []);
  assert.deepEqual(refusedIds(gate + unit + job("${{ github.event_name == 'push' }}")), []);
  assert.deepEqual(refusedIds(gate + unit + job("${{ github.event_name == 'schedule' }}")), ["extra"]);
  assert.deepEqual(refusedIds(gate + unit + job("${{ matrix.evidence }}")), ["extra"]);
  assert.deepEqual(refusedIds(gate + unit + job("false")), ["extra"]);
});

test("a job that never runs on a push has nothing to choose", () => {
  assert.deepEqual(refusedIds(gate + unit + "  nightly:\n    if: github.event_name == 'schedule'\n"), []);
});

test("a job whose `if:` cannot be read counts as running on a push", () => {
  assert.deepEqual(refusedIds(gate + unit + "  odd:\n    if: matrix.a == 'b'\n"), ["odd"]);
});

test("a listed job passes with its reason", () => {
  const sorted = sort(gate + unit + "  extra:\n    runs-on: x\n", { extra: "a person acts on it" });
  assert.deepEqual(sorted.refused, []);
  assert.deepEqual(
    sorted.listed.map((job) => [job.id, job.reason]),
    [["extra", "a person acts on it"]],
  );
});

test("a listing with no reason, or that no longer does anything, is refused", () => {
  assert.deepEqual(refusedIds(gate + unit + "  extra:\n    runs-on: x\n", { extra: " " }), ["extra"]);
  assert.deepEqual(refusedIds(gate + unit, { gone: "it left" }), ["gone"]);
  assert.deepEqual(refusedIds(gate + unit, { unit: "it is required now" }), ["unit"]);
});

test("a required check that no job posts is refused: renaming a job must not end its gating", () => {
  const { refused } = sortJobs(workflow(unit), { required: ["the gate"], listed: {} });
  assert.deepEqual(
    refused.map((job) => job.id),
    ["unit", "the gate"],
  );
  assert.match(refused[1].why, /no job/);
});

test("a required name matches a job whose name is written with the matrix", () => {
  const matrixed = "  app:\n    name: app builds (${{ matrix.os }}${{ matrix.evidence && ', x' || '' }})\n";
  const { required, refused } = sortJobs(workflow(matrixed), {
    required: ["app builds (macos-latest)", "app builds (ubuntu-24.04)"],
    listed: {},
  });
  assert.deepEqual(refused, []);
  assert.deepEqual(
    required.map((job) => job.id),
    ["app"],
  );
});

test("what main requires and these lists disagree on is named both ways", () => {
  const live = [...REQUIRED_CHECKS, ...REQUIRED_ELSEWHERE];
  assert.deepEqual(requiredDrift(live), { missing: [], extra: [] });
  assert.deepEqual(requiredDrift(["new check", ...live.slice(1)]), {
    missing: ["new check"],
    extra: [live[0]],
  });
});

const run = (args) => spawnSync("node", [SCRIPT, ...args], { encoding: "utf8" });

test("the command names every job's standing, and fails on a refused one", () => {
  const dir = mkdtempSync(join(tmpdir(), "ci-push-jobs-"));
  try {
    const good = run([CI]);
    assert.equal(good.status, 0, good.stdout + good.stderr);
    assert.match(good.stdout, /listed {2}changes/);
    // Required since #4335: a required check names it, so it is not listed.
    assert.match(good.stdout, /^required {2}parity$/m);
    const bad = join(dir, "ci.yml");
    writeFileSync(bad, `${readFileSync(CI, "utf8").trimEnd()}\n\n  extra:\n    runs-on: x\n    steps:\n      - run: false\n`);
    const refused = run([bad]);
    assert.equal(refused.status, 1);
    assert.match(refused.stderr, /"extra"/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

// `ci.yml` as it stands: this is the check itself.
test("every job of ci.yml that runs on a push is required, evidence or listed", () => {
  const { refused } = sortJobs(readFileSync(CI, "utf8"), { required: REQUIRED_CHECKS, listed: LISTED });
  assert.deepEqual(
    refused.map((job) => job.why),
    [],
  );
});

test("ci.yml's standings are the ones this ticket read", () => {
  const sorted = sortJobs(readFileSync(CI, "utf8"), { required: REQUIRED_CHECKS, listed: LISTED });
  const ids = (list) => list.map((job) => job.id).sort();
  assert.deepEqual(ids(sorted.listed), Object.keys(LISTED).sort());
  // The macOS leg runs in `outcome-bars.yml` since 2026-11-26, so `ci`'s run (which `release.yml`
  // and `tools/land.mjs` read) no longer holds it. Since #9069 a push runs neither Pool setup's
  // run nor the Rust parts: the merge group's run of the same commit passed them, and
  // `queue-verdict` carries that into the push's run. The Linux leg still runs on a push, required
  // through its carrier since #5277: the queue does not gate on it, so its group may cancel it.
  assert.ok(!ids([...sorted.evidence, ...sorted.reached, ...sorted.required]).includes("outcome-bars"));
  assert.ok(ids(sorted.reached).includes("outcome-bars-linux"));
  assert.ok(ids(sorted.required).includes("outcome-bars-linux-checks"));
  for (const id of ["pool-setup-scenario", "pool-setup-scenario-checks", "rust", "rust-checks"]) {
    assert.ok(ids(sorted.absent).includes(id), `${id} is skipped on a push`);
  }
  assert.ok(ids(sorted.reached).includes("rust-build"));
  assert.ok(ids(sorted.required).includes("parity"));
  assert.ok(ids(sorted.required).includes("remote-parity"));
  assert.ok(!("parity" in LISTED));
  assert.ok(ids(sorted.absent).includes("fedora"));
});

test("the tools' tests, this one among them, run in a job a required check reads", () => {
  const jobs = jobsOf(readFileSync(CI, "utf8"));
  const web = jobs.find((job) => job.id === "web");
  assert.ok(web.text.includes('node --test "../tools/*.test.mjs"'));
  // A pull request's and a merge group's run read it; a push leaves it to the queue (#9069).
  const checks = jobs.find((job) => job.id === "web-checks");
  assert.ok(REQUIRED_CHECKS.includes(checks.name));
  assert.ok(checks.reads.includes("web"));
  assert.ok(queueChecks(readFileSync(CI, "utf8")).includes(checks.name));
});

// **A push to main runs only what the merge queue did not (#9069, ADR 0127 as amended
// 2026-12-05).** The push is the merge group's own commit, already run by the queue, so it runs
// the jobs named in `ON_PUSH` and no other: a new job starts out skipped on a push, and one that
// stops running on it has to leave the list. Each is there for a reason the list says.
test("the jobs of ci.yml that run on a push to main are exactly ON_PUSH", () => {
  const jobs = jobsOf(readFileSync(CI, "utf8"));
  assert.deepEqual(
    jobs.filter(onPush).map((job) => job.id).sort(),
    Object.keys(ON_PUSH).sort(),
  );
  for (const [id, reason] of Object.entries(ON_PUSH)) assert.ok(reason.length >= 40, `${id}: say why it runs on a push`);
});

/**
 * Each job #9069 took off a push, with its `if:` as main had it the commit before
 * (a2f1655f50): what a pull request's and a merge group's run still read. Removing the push's
 * clause cannot change what either reads (it is true on both), so only a record kept apart from
 * ci.yml can say whether the rest moved. A change to one of these that is meant goes here too.
 */
const BEFORE_9069 = {
  rust: "${{ !cancelled() && needs.changes.outputs.rust != 'false' && needs.rust-build.result == 'success' }}",
  "rust-app": "${{ !cancelled() && needs.changes.outputs.rust != 'false' && needs.rust-build-app.result == 'success' }}",
  "rust-app-e2e-parts": "${{ !cancelled() && needs.changes.outputs.rust != 'false' && needs.rust-build-app-e2e.result == 'success' }}",
  "rust-app-e2e": "${{ !cancelled() && needs.changes.outputs.rust != 'false' }}",
  "git-lfs": "${{ !cancelled() && needs.changes.outputs.rust != 'false' }}",
  "rust-doctests": "${{ !cancelled() && needs.changes.outputs.rust != 'false' }}",
  forgeroute: "${{ !cancelled() && needs.changes.outputs.rust != 'false' }}",
  "rust-checks": "${{ !cancelled() }}",
  web: "${{ !cancelled() }}",
  "web-checks": "${{ !cancelled() }}",
  recorded: "${{ !cancelled() }}",
  scenario: "${{ !cancelled() && needs.changes.outputs.scenario != 'false' && github.event_name != 'pull_request' }}",
  "scenario-checks": "${{ !cancelled() }}",
  "scenario-linux": "${{ !cancelled() && needs.changes.outputs.scenario != 'false' }}",
  "pool-setup-scenario": "${{ !cancelled() && (github.event_name != 'pull_request' || needs.changes.outputs.pool-setup != 'false') }}",
  "pool-setup-scenario-checks": "${{ !cancelled() }}",
  "scenario-linux-checks": "${{ !cancelled() }}",
};

/** A job's `if:` less the clause that takes it off a push, wherever in the `&&`s it stands. */
const lessThePush = (source) =>
  source.replace("github.event_name != 'push' && ", "").replace(" && github.event_name != 'push'", "");

test("a pull request's and a merge group's run are what they were: only a push is slimmed", () => {
  const jobs = new Map(jobsOf(readFileSync(CI, "utf8")).map((job) => [job.id, job]));
  for (const [id, before] of Object.entries(BEFORE_9069)) {
    const job = jobs.get(id);
    assert.ok(job, `${id} is gone from ci.yml: take it off BEFORE_9069`);
    assert.match(job.if, /github\.event_name != 'push'/, `${id} runs on a push again: take it off BEFORE_9069`);
    assert.equal(lessThePush(job.if), before, `${id}'s if: moved for a pull request or a merge group`);
  }
});

/**
 * The jobs that save a Rust cache on main: rust-cache's `save-if` names `refs/heads/main`, in the
 * job's own steps or in the steps it takes by anchor (`steps: *scenario-steps`).
 */
const mainSavers = (text) => {
  const jobs = jobsOf(text);
  const anchored = new Map();
  for (const job of jobs) {
    const at = /^ {4}steps: &([\w-]+)$/m.exec(job.text);
    if (at) anchored.set(at[1], job.text.slice(at.index));
  }
  const saves = (steps) => /save-if: \$\{\{ github\.ref == 'refs\/heads\/main'/.test(steps);
  return jobs
    .filter((job) => saves(job.text) || saves(anchored.get(/^ {4}steps: \*([\w-]+)$/m.exec(job.text)?.[1]) ?? ""))
    .map((job) => job.id);
};

test("every job that saves a Rust cache on main saves it on the push, or is listed as the nightly's", () => {
  const text = readFileSync(CI, "utf8");
  const jobs = new Map(jobsOf(text).map((job) => [job.id, job]));
  for (const id of mainSavers(text)) {
    const onTheNight = id in NIGHTLY_CACHES;
    assert.notEqual(onPush(jobs.get(id)), onTheNight, `${id}: save on the push, or list it in NIGHTLY_CACHES (not both)`);
  }
  for (const [id, reason] of Object.entries(NIGHTLY_CACHES)) {
    assert.ok(mainSavers(text).includes(id), `${id} is in NIGHTLY_CACHES but saves no cache on main`);
    assert.ok(reason.length >= 40, `${id}: say why the nightly's save is enough`);
  }
});

test("the queue's verdict names the checks the push leaves to the merge group's run", () => {
  const leftToQueue = queueChecks(readFileSync(CI, "utf8"));
  // What the push runs itself it need not read from the queue: the parity checks and the outcome
  // bars' Linux leg (the queue's run of them is often cut short by `stale-group`), the app builds
  // and the licences.
  assert.deepEqual(leftToQueue, [
    "recorded behaviour",
    "rust (fmt, clippy, test)",
    "scenario tests (macos-latest)",
    "scenario tests (ubuntu-24.04)",
    "scenario tests (ubuntu-24.04, Pool setup on Docker)",
    "web (types, lint, format, test)",
  ]);
});

test("the queue's verdict is green only when every check it reads passed in a merge group's run", () => {
  const want = ["web", "rust"];
  assert.deepEqual(queueVerdict([], want), { green: false, why: "no merge group ran this commit" });
  assert.deepEqual(
    queueVerdict([[{ name: "web", conclusion: "success" }, { name: "rust", conclusion: "success" }, { name: "parity", conclusion: "cancelled" }]], want),
    { green: true, why: "" },
  );
  assert.deepEqual(queueVerdict([[{ name: "web", conclusion: "success" }, { name: "rust", conclusion: "failure" }]], want), {
    green: false,
    why: "not green in the merge queue: rust (failure)",
  });
  assert.deepEqual(queueVerdict([[{ name: "web", conclusion: "success" }]], want), {
    green: false,
    why: "not green in the merge queue: rust (never ran)",
  });
  // A check that passed in any of the commit's merge group runs (a re-run, say) passed.
  assert.deepEqual(
    queueVerdict(
      [
        [{ name: "web", conclusion: "success" }, { name: "rust", conclusion: "failure" }],
        [{ name: "rust", conclusion: "success" }],
      ],
      want,
    ),
    { green: true, why: "" },
  );
});

// **The queue merges once the checks its ruleset names pass, and `stale-group` then cancels the
// rest of the group's run (#9069 review).** A check the ruleset does not gate may still be running
// when the group merges, so its `cancelled` says nothing about the commit, and the push's verdict
// must not read it.
test("a check the merge queue does not gate on, cancelled when its group merged, cannot turn the verdict red", () => {
  // The group's run as the queue leaves it: the ruleset's checks of ci.yml passed (research of
  // 2026-12-05, §3), and the rest cut short when it merged.
  const gated = [
    "app builds (macos-latest)",
    "app builds (ubuntu-24.04)",
    "recorded behaviour",
    "rust (fmt, clippy, test)",
    "rust (licences, advisories)",
    "scenario tests (macos-latest)",
    "scenario tests (ubuntu-24.04)",
    "scenario tests (ubuntu-24.04, Pool setup on Docker)",
    "web (types, lint, format, test)",
  ];
  const run = [
    ...gated.map((name) => ({ name, conclusion: "success" })),
    { name: "outcome bars (ubuntu-24.04)", conclusion: "cancelled" },
    { name: "parity against Docker on another machine, over SSH and TLS", conclusion: "cancelled" },
    { name: "forge route tests (macos-latest)", conclusion: "cancelled" },
  ];
  assert.deepEqual(queueVerdict([run], queueChecks(readFileSync(CI, "utf8"))), { green: true, why: "" });
});

test("queue-verdict asks the merge group only for checks the queue gates on, and the queue gates every required check the push skips", () => {
  const text = readFileSync(CI, "utf8");
  for (const check of queueChecks(text)) {
    assert.ok(QUEUE_GATES.includes(check), `${check}: the queue may merge before it ends, so its group's run cannot vouch for it`);
  }
  const pushed = jobsOf(text).filter(onPush);
  const skipped = REQUIRED_CHECKS.filter((check) => !pushed.some((job) => nameMatches(job.name, check)));
  for (const check of skipped) {
    assert.ok(QUEUE_GATES.includes(check), `${check}: required, skipped on a push and not gated by the queue, so nothing ran it to the end`);
  }
  assert.deepEqual(new Set(queueChecks(text)), new Set(skipped));
});


/** The two reads `queue-verdict` makes, answered: the commit's merge group runs, and each one's jobs. */
const answering = (runs) => (args) => {
  const path = args.find((arg) => arg.startsWith("repos/"));
  if (path.includes("/workflows/ci.yml/runs?")) return { workflow_runs: runs.map((_, id) => ({ id })) };
  const id = Number(/\/runs\/(\d+)\/jobs/.exec(path)[1]);
  return [{ jobs: runs[id] }];
};
const verdictOf = ({ gh, want = ["web"] }) => {
  const lines = [];
  const slept = [];
  const code = queueVerdictMain({ sha: "abc", repo: "o/r", want, gh, sleep: (s) => slept.push(s), log: (line) => lines.push(line) });
  return { code, lines, slept };
};

test("queue-verdict asks GitHub again for about three minutes before it gives up", () => {
  let calls = 0;
  const flaky = (args) => {
    calls += 1;
    if (calls <= 3) throw new Error("HTTP 502: Bad Gateway");
    return answering([[{ name: "web", conclusion: "success" }]])(args);
  };
  const { code, slept } = verdictOf({ gh: flaky });
  assert.equal(code, 0);
  assert.equal(slept.length, 3);
  const never = verdictOf({ gh: () => { throw new Error("HTTP 403: API rate limit exceeded"); } });
  const waited = never.slept.reduce((a, b) => a + b, 0);
  assert.ok(waited >= 170 && waited <= 240, `waited ${waited} s`);
});

test("queue-verdict that cannot read GitHub says so in one error, naming the cause, and throws nothing", () => {
  const { code, lines } = verdictOf({ gh: () => { throw new Error("HTTP 403: API rate limit exceeded"); } });
  assert.equal(code, 1);
  const errors = lines.filter((line) => line.startsWith("::error"));
  assert.equal(errors.length, 1);
  assert.match(errors[0], /^::error title=queue verdict::/);
  assert.match(errors[0], /GitHub's API/);
  assert.match(errors[0], /API rate limit exceeded/);
  assert.match(errors[0], /re-run/i);
});

test("a commit no merge group ran is red, with an error that says how to clear it", () => {
  const { code, lines } = verdictOf({ gh: answering([]) });
  assert.equal(code, 1);
  const [error] = lines.filter((line) => line.startsWith("::error"));
  assert.match(error, /without the merge queue/);
  assert.match(error, /web/, "it names the checks nothing ran");
  assert.match(error, /fixes-main/, "it says how main goes green again");
});

test("queue-verdict is green when the merge group passed every check it asks for", () => {
  const { code, lines } = verdictOf({ gh: answering([[{ name: "web", conclusion: "success" }]]) });
  assert.equal(code, 0);
  assert.ok(!lines.some((line) => line.startsWith("::error")));
});

/** Each artifact step of `job`: `{ uses: "upload" | "download", name, if }`, read from its steps' text. */
const artifactSteps = (job) =>
  job.text
    .split(/\n(?= {6}- )/)
    .map((step) => ({
      uses: /uses: actions\/(upload|download)-artifact@/.exec(step)?.[1],
      name: /\n {10}name: (.+)/.exec(step)?.[1]?.trim(),
      if: /(?:^ {6}- |\n {8})if: (.+)/.exec(step)?.[1]?.trim(),
    }))
    .filter((step) => step.uses !== undefined);

// A push runs a build to save its cache (#9069), not for the parts that took its archive, which
// the push skips: uploading the archive there spent minutes and storage that nothing read.
test("a push hands no artifact to a job when no job of the push takes it", () => {
  const jobs = jobsOf(readFileSync(CI, "utf8"));
  const pushed = jobs.filter(onPush);
  const handedOn = new Set(jobs.flatMap(artifactSteps).filter((step) => step.uses === "download").map((step) => step.name));
  const takenOnPush = new Set(pushed.flatMap(artifactSteps).filter((step) => step.uses === "download").map((step) => step.name));
  for (const job of pushed) {
    for (const step of artifactSteps(job)) {
      if (step.uses !== "upload" || !handedOn.has(step.name) || takenOnPush.has(step.name)) continue;
      assert.equal(evaluate(step.if ?? "true"), false, `${job.id} uploads ${step.name} on a push, where no job takes it`);
    }
  }
});
