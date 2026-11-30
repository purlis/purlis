// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// `budget-run.yml`'s shape (#7737, spec #7730): the budget run measures on the benchmark Mac alone,
// from no trigger a pull request can reach, one run at a time with none cancelled once started,
// with `release.yml`'s steps for a persistent runner and its light checkout, `outcome-bars.yml`'s
// paint check, in both renderer arms. Run with `node --test tools/`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { ROWS } from "./budget-series.mjs";
import { jobLines } from "./workflow-jobs.mjs";

const text = readFileSync(new URL("../.github/workflows/budget-run.yml", import.meta.url), "utf8");

/** The workflow's jobs, each as its own lines (comments kept), by name. */
const jobsOf = (text) => Object.fromEntries(jobLines(text, { comments: true }));

/** The steps of the list after `header`, each as its lines, comments left out. */
function stepsAfter(yml, header) {
  const lines = yml.split("\n");
  const at = lines.findIndex((line) => header.test(line));
  assert.ok(at >= 0, `no ${header} line`);
  const steps = [];
  for (const line of lines.slice(at + 1)) {
    if (line !== "" && !line.startsWith("      ")) break;
    if (line.startsWith("      - ")) steps.push([]);
    if (steps.length > 0 && line.trim() !== "" && !/^\s*#/.test(line)) steps.at(-1).push(line);
  }
  return steps.map((step) => step.join("\n"));
}

const code = (lines) => lines.filter((l) => !/^\s*#/.test(l));
const jobs = jobsOf(text);
const mac = code(jobs["budget-run"]).join("\n");
/** The steps of the job `job`, each as its lines. */
const stepsOf = (job) => {
  const lines = text.split("\n");
  const from = lines.findIndex((l) => new RegExp(`^ {2}${job}:\\s*$`).test(l));
  const next = lines.findIndex((l, i) => i > from && /^ {2}[\w-]+:\s*$/.test(l));
  return stepsAfter(lines.slice(from, next < 0 ? undefined : next).join("\n"), /^ {4}steps:$/);
};
const macSteps = () => stepsOf("budget-run");
const named = (name) => macSteps().find((step) => step.includes(`- name: ${name}`));
const recordSteps = () => stepsOf("budget-record");

test("it starts on main's push and nightly, and on nothing else", () => {
  // The whole `on:` block, comments aside: no other trigger, so no pull request reaches it
  // (`tools/no-self-hosted-on-pull-request.test.mjs` holds that too).
  const on = /\non:\n((?:[ #].*\n|\n)+?)(?=\S)/.exec(text)?.[1] ?? "";
  assert.deepEqual(code(on.split("\n")).filter((l) => l.trim() !== ""), [
    "  push:",
    "    branches: [main]",
    "  schedule:",
    '    - cron: "17 3 * * *"',
  ]);
});

test("the Mac job's runner is BUDGET_RUN_RUNNER, with no fallback, and it runs only on a self-hosted one", () => {
  const runner = /^ {4}runs-on: (.*)$/m.exec(mac)?.[1];
  assert.equal(runner, "${{ fromJSON(vars.BUDGET_RUN_RUNNER) }}");
  assert.doesNotMatch(runner, /\|\||macos-|ubuntu-/);
  // Unset, or set to a hosted label, the job is skipped: it never queues on GitHub's runners.
  assert.match(mac, /^ {4}if: contains\(vars\.BUDGET_RUN_RUNNER, 'self-hosted'\)$/m);
});

test("one run at a time and the newest pending push, none cancelled once started, and the nightly queues", () => {
  const block = /\nconcurrency:\n((?: {2}.*\n|\s*\n)+)/.exec(text)?.[1] ?? "";
  const lines = code(block.split("\n")).join("\n");
  assert.match(lines, /cancel-in-progress: false/);
  // Grouped by the event, never by the commit: one group for main's pushes, one for the nightly.
  assert.match(lines, /group: budget-run-\$\{\{ github\.event_name == 'schedule' && 'nightly' \|\| 'main' \}\}/);
  assert.doesNotMatch(lines, /github\.sha|github\.run_id/);
  assert.doesNotMatch(text, /cancel-in-progress: true/);
});

test("the Mac job has release.yml's steps for a persistent runner and outcome-bars.yml's paint check, each only where it is self-hosted", () => {
  for (const name of [
    "A self-hosted runner's workspace starts empty",
    "A self-hosted runner's Cargo, rustup and temporary folder are this job's own",
    "A self-hosted Mac's window can be painted",
  ]) {
    const step = named(name);
    assert.ok(step, `no step ${name}`);
    assert.match(step, /if: runner\.environment == 'self-hosted'/, name);
  }
  assert.match(named("Say that these rows ran on the benchmark Mac"), /GITHUB_STEP_SUMMARY/);
  assert.match(named("A self-hosted runner keeps no job folder"), /if: always\(\) && runner\.environment == 'self-hosted'/);
  assert.match(named("A self-hosted runner keeps no job folder"), /rm -rf "\$JOB_HOME"/);
  // The workspace is emptied before the checkout, and the job's homes set before the toolchain.
  const order = macSteps().map((s) => /^ {6}- (?:name|uses): (.*)$/m.exec(s)?.[1] ?? s);
  const at = (what) => order.findIndex((n) => n.startsWith(what));
  assert.ok(at("A self-hosted runner's workspace starts empty") < at("actions/checkout"));
  assert.ok(at("A self-hosted runner's Cargo") < at("./.github/actions/rust-toolchain"));
  assert.equal(at("A self-hosted runner keeps no job folder"), order.length - 1);
});

test("the Mac job's checkout is the light one, without the story baselines", () => {
  const checkout = macSteps().find((s) => s.includes("actions/checkout@"));
  assert.match(checkout, /filter: blob:none/);
  assert.match(checkout, /sparse-checkout-cone-mode: false/);
  assert.match(checkout, /!\*\*\/__screenshots__\//);
  assert.match(checkout, /persist-credentials: false/);
});

test("it measures L2 with the window bench, in both renderer arms, on the stand-in harness's build", () => {
  const bench = named("L2, a tab or pane switch, in both renderer arms");
  assert.match(bench, /node tools\/bench\.mjs --skip-build --only window --arms dom,webgl/);
  assert.match(bench, /--specs burst\.bench\.ts --grep "tab switch\|pane switch"/);
  assert.match(bench, /--target-dir target\/dev-release/);
  const build = named("Build the app, the stand-in harness and the CLI for the window bench");
  assert.match(build, /--features e2e/);
  assert.match(build, /-p fake-harness/);
  assert.match(build, /--profile dev-release/);
  assert.match(named("The results as macos-max series points"), /node tools\/budget-series\.mjs/);
});

/**
 * **The tests the bench step's `--grep` picks out, and that each stands alone** (#7737). The step
 * runs one spec file with `--mochaOpts.grep`, so only the matching tests run, and a test that
 * leaned on a tab, a pane or a value an earlier test of its file left would find nothing there.
 * Each test opens what it measures, and this holds the file to the shape that keeps that true:
 * the grep picks at least one test, every test starts with the window emptied by the hook after
 * the one before (`afterEach(closeEverything)`), no hook opens anything (only `before(ready)`,
 * that hook and the `after` that records), and the describe keeps no `let` for one test to hand
 * the next. Run 46326204284 failed in the test's own first `openTab`, not over a sibling's
 * state: what that was is `app/src/bench.nextPane.test.ts`.
 */
test("the bench step's --grep picks tests that stand alone in their spec file", () => {
  const bench = named("L2, a tab or pane switch, in both renderer arms");
  const spec = bench.match(/--specs (\S+)/)?.[1];
  const grep = bench.match(/--grep "([^"]+)"/)?.[1];
  assert.ok(spec && grep, "the bench step names one spec file and a --grep");
  const source = readFileSync(
    new URL(`../app/e2e/bench/${spec}`, import.meta.url),
    "utf8",
  );
  const describe = source.match(/^describe\("([^"]+)"/m)?.[1];
  assert.ok(describe, `${spec} has one describe, by a plain name`);

  // Mocha matches the grep against a test's full title: its describe's, a space, then its own.
  const titles = [...source.matchAll(/^\s*it\("([^"]+)"/gm)].map(
    (m) => `${describe} ${m[1]}`,
  );
  const picked = titles.filter((title) => new RegExp(grep).test(title));
  assert.ok(
    picked.length > 0,
    `--grep "${grep}" picks no test of ${spec}: ${titles.join("; ")}`,
  );

  const hooks = [
    ...source.matchAll(/^\s*(before|beforeEach|after|afterEach)\((.*)$/gm),
  ].map((m) => `${m[1]}(${m[2]}`);
  assert.deepEqual(
    hooks.filter((hook) => !/^after\(\(\) => record\(/.test(hook)),
    ["before(ready);", "afterEach(closeEverything);"],
    `${spec}'s hooks open nothing a test could lean on, and empty the window after each test`,
  );
  const inDescribe = source.slice(source.indexOf("describe("));
  assert.doesNotMatch(
    inDescribe,
    /^ {2}let /m,
    `${spec}'s describe keeps no state between tests`,
  );
});

/**
 * **Every case the series step asks for is recorded by a test the `--grep` picks** (#8012). The
 * series step fails a run that misses one (#8283), so a row added to `budget-series.mjs`'s `ROWS`
 * without its test in the grep would turn every budget run red, and a test dropped from the grep
 * would too: this says which, before the Mac does.
 */
test("the bench step's --grep picks a test that records each case the series step asks for", () => {
  const bench = named("L2, a tab or pane switch, in both renderer arms");
  const spec = bench.match(/--specs (\S+)/)?.[1];
  const grep = new RegExp(bench.match(/--grep "([^"]+)"/)?.[1]);
  const source = readFileSync(new URL(`../app/e2e/bench/${spec}`, import.meta.url), "utf8");
  const describe = source.match(/^describe\("([^"]+)"/m)?.[1];
  // Each test's body runs from its `it(` to the next one's, or to the end of the file.
  const starts = [...source.matchAll(/^\s*it\("([^"]+)"/gm)];
  const recorded = starts
    .filter((m) => grep.test(`${describe} ${m[1]}`))
    .flatMap((m) => {
      const next = starts.find((n) => n.index > m.index);
      const body = source.slice(m.index, next?.index);
      return [...body.matchAll(/results\["([^"]+)"\]/g)].map((r) => r[1]);
    });
  for (const row of ROWS) {
    assert.equal(`${row.spec}.bench.ts`, spec, `${row.row} ${row.case} is measured by the bench step's spec`);
    assert.ok(
      recorded.includes(row.case),
      `${row.row} ${row.case}: no test that --grep "${grep.source}" picks records it (${recorded.join("; ")})`,
    );
  }
});

test("a run that measured nothing, or not every row asked for, fails the job (run 46263494936)", () => {
  // The bench keeps a failed spec in its results and exits 0: the series step is the one that
  // knows which rows and arms were asked for, so it is the one that fails.
  const series = named("The results as macos-max series points");
  const arms = /--arms (\S+)/.exec(named("L2, a tab or pane switch, in both renderer arms"))[1];
  assert.match(series, new RegExp(`node tools/budget-series\\.mjs[^]*--arms ${arms} `));
  assert.match(series, /set -euo pipefail/);
  assert.doesNotMatch(series, /budget-series\.mjs[^\n]*(\|\| true|; true)/);
  assert.doesNotMatch(series, /continue-on-error/);
  // The bench's results are kept for the artifact before the step can fail on them.
  assert.ok(series.indexOf('cp "$results" budget/results.json') < series.indexOf("node tools/budget-series.mjs"));
});

test("only the record job writes, on a GitHub-hosted runner, on main, after the Mac's run", () => {
  const writers = Object.entries(jobs)
    .filter(([, lines]) => lines.some((l) => /^\s+contents:\s*write\b/.test(l)))
    .map(([name]) => name);
  assert.deepEqual(writers, ["budget-record"]);
  const record = code(jobs["budget-record"]).join("\n");
  assert.match(record, /^ {4}runs-on: ubuntu-24\.04$/m);
  assert.match(record, /^ {4}needs: budget-run$/m);
  assert.match(record, /^ {4}if: github\.ref == 'refs\/heads\/main' && needs\.budget-run\.result == 'success'$/m);
  assert.match(record, /benchmark-data-dir-path: macos-max/);
  assert.match(record, /name: budget run \(macos-max\)\n/);
  assert.match(record, /name: budget run \(macos-max, evidence\)/);
  assert.doesNotMatch(record, /rust-cache|actions\/cache|cache:/);
  // The Mac never holds a token that writes.
  assert.doesNotMatch(mac, /contents:\s*write|secrets\./);
});

test("the series file is recorded as the trend and the evidence file as the evidence, never crossed", () => {
  // The Mac's step writes each to its own path: the pinned screen's points to `--out`, any other's
  // to `--evidence-out`.
  const points = named("The results as macos-max series points");
  assert.match(points, /--out budget\/series\.json --evidence-out budget\/evidence\.json/);
  // The record job hands each file to its own data set, and runs each step only when its file came.
  const recording = (file) => {
    const steps = recordSteps().filter((s) => s.includes(`output-file-path: budget/${file}`));
    assert.equal(steps.length, 1, `one step records ${file}`);
    return steps[0];
  };
  const series = recording("series.json");
  assert.match(series, /^ {10}name: budget run \(macos-max\)$/m);
  assert.match(series, /if: hashFiles\('budget\/series\.json'\) != ''/);
  const evidence = recording("evidence.json");
  assert.match(evidence, /^ {10}name: budget run \(macos-max, evidence\)$/m);
  assert.match(evidence, /if: hashFiles\('budget\/evidence\.json'\) != ''/);
});

test("the record job keeps no token in its checkout, and pushes with one only where it pushes", () => {
  const checkout = recordSteps().find((s) => s.includes("actions/checkout@"));
  assert.match(checkout, /persist-credentials: false/);
  // The branch made once is pushed with the token as that one command's header, in git's
  // environment (#8041), never in its arguments or `.git/config`.
  const made = recordSteps().find((s) => s.includes("- name: The benchmarks branch, made once"));
  assert.match(made, /TOKEN: \$\{\{ secrets\.GITHUB_TOKEN \}\}/);
  assert.match(made, /GIT_CONFIG_KEY_0=http\.https:\/\/github\.com\/\.extraheader \\\n\s+GIT_CONFIG_VALUE_0="AUTHORIZATION: basic \$auth" git push origin/);
  assert.doesNotMatch(made, /git -c/);
  assert.doesNotMatch(made, /git config|x-access-token:\$\{\{/);
  // github-action-benchmark commits and pushes nothing (#8014); `tools/benchmarks-push.sh` pushes,
  // with the token as its own commands' header, in git's environment, never written to
  // `.git/config` (benchmarks-push.test.mjs runs it).
  for (const step of recordSteps().filter((s) => s.includes("github-action-benchmark@"))) {
    assert.match(step, /github-token: \$\{\{ secrets\.GITHUB_TOKEN \}\}/);
    assert.match(step, /auto-push: false/);
  }
  const push = recordSteps().find((s) => s.includes("run: tools/benchmarks-push.sh"));
  assert.match(push, /TOKEN: \$\{\{ secrets\.GITHUB_TOKEN \}\}/);
  const script = readFileSync(new URL("./benchmarks-push.sh", import.meta.url), "utf8");
  assert.match(script, /config http\.https:\/\/github\.com\/\.extraheader "AUTHORIZATION: basic \$auth"/);
  assert.doesNotMatch(script, /git -c/);
  assert.doesNotMatch(script, /git config|remote set-url/);
});

test("no record job waits in a group, where a third would replace the one waiting and lose its point", () => {
  const record = code(jobs["budget-record"]).join("\n");
  assert.doesNotMatch(record, /^ {4}concurrency:/m);
});

test("a run that brought both files records neither, with one error, before either action fetches", () => {
  // Each action fetches `benchmarks` and commits onto it: a second after a first, with the first's
  // commit not pushed, is refused as non-fast-forward (#8041). `budget-series.mjs` writes one file.
  const steps = recordSteps();
  const guard = steps.findIndex((s) =>
    s.includes("if: hashFiles('budget/series.json') != '' && hashFiles('budget/evidence.json') != ''"),
  );
  assert.ok(guard >= 0, "no step refuses both files");
  assert.match(steps[guard], /::error title=[^:]+::/);
  assert.match(steps[guard], /exit 1/);
  const first = steps.findIndex((s) => s.includes("uses: benchmark-action/github-action-benchmark@"));
  assert.ok(guard < first, "the refusal comes after the first record");
});
