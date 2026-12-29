// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **A stalled checkout ends, and is tried again.** git waits for ever on a transfer that stops
// partway, and `actions/checkout` tries again only once git has failed. On 2026-12-26 such stalls
// held required jobs to their time limits, and the merge queue dropped the pull requests. git's
// low-speed limit ends most of them; on 2026-12-27 one sat 29 minutes past it (#10780), so the
// checkout step has a limit of its own too, and a second step tries once more.

import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

import { jobsOf } from "./ci-push-jobs.mjs";

const WORKFLOWS = new URL("../.github/workflows/", import.meta.url);
const read = (file) => readFileSync(new URL(file, WORKFLOWS), "utf8");

for (const workflow of ["ci", "docs", "stories"]) {
  test(`${workflow}.yml gives every git a limit on a stalled transfer`, () => {
    // The workflow's own `env:`, which every job and step gets: the lines indented under it.
    const env = /^env:\n((?:(?: {2}.*)?\n)+)/m.exec(read(`${workflow}.yml`))?.[1] ?? "";
    assert.match(env, /^ {2}GIT_HTTP_LOW_SPEED_LIMIT: "[1-9]\d*"$/m);
    const seconds = Number(/^ {2}GIT_HTTP_LOW_SPEED_TIME: "(\d+)"$/m.exec(env)?.[1]);
    // Over what 99 in 100 whole checkouts take (135 s), and low enough that the checkout step,
    // which has 5 minutes, still has time for a second try of its own (about 70 s).
    assert.ok(seconds > 135 && seconds <= 200, `GIT_HTTP_LOW_SPEED_TIME is ${seconds}`);
  });
}

/** One trigger's lines in a workflow's `on:`, or undefined when it has none. */
function trigger(text, name) {
  const lines = text.split("\n").filter((line) => !/^\s*#/.test(line));
  const from = lines.slice(lines.indexOf("on:") + 1);
  const until = from.findIndex((line) => /^\S/.test(line));
  const block = from.slice(0, until < 0 ? undefined : until);
  const at = block.findIndex((line) => line.startsWith(`  ${name}:`));
  if (at < 0) return undefined;
  const rest = block.slice(at + 1);
  const end = rest.findIndex((line) => /^ {2}\S/.test(line));
  return rest.slice(0, end < 0 ? undefined : end).join("\n");
}

/** Whether a merge can wait on a workflow: the queue runs it, or a pull request does whatever it changes. */
function hot(text) {
  const pull = trigger(text, "pull_request");
  return trigger(text, "merge_group") !== undefined || (pull !== undefined && !/^ {4}paths:/m.test(pull));
}

/** A job's steps, each its lines, the first with its dash taken off (`jobsOf` drops comments). */
function stepsOf(job) {
  const steps = [];
  for (const line of job.text.split("\n")) {
    if (/^ {6}- /.test(line)) steps.push([line.replace("- ", "  ")]);
    else if (/^ {8}/.test(line)) steps.at(-1)?.push(line);
  }
  return steps;
}
const keyOf = (step, name) => step.find((line) => line.startsWith(`        ${name}: `))?.slice(name.length + 10);
const withOf = (step) => step.filter((line) => /^ {10}/.test(line)).join("\n");
const isCheckout = (step) => keyOf(step, "uses")?.startsWith("actions/checkout@") ?? false;

/** What is wrong with a workflow's checkouts, one line each. */
function checkoutProblems(text) {
  const problems = [];
  for (const job of jobsOf(text)) {
    const checkouts = stepsOf(job).flatMap((step, at, all) => (isCheckout(step) ? [{ step, next: all[at + 1] }] : []));
    let limits = 0;
    for (const { step, next } of checkouts) {
      const limit = Number(keyOf(step, "timeout-minutes"));
      // The merge queue's checkouts took 182 s at most, but for one of 309 s (677 of them, 2026-12-27).
      if (!(limit >= 4 && limit <= 6)) problems.push(`${job.id}: a checkout's limit is ${limit} minutes`);
      limits += limit;
      if (keyOf(step, "if")?.endsWith(".outcome == 'failure'")) {
        if (keyOf(step, "continue-on-error")) problems.push(`${job.id}: a failed second checkout is passed over`);
        continue;
      }
      if (keyOf(step, "continue-on-error") !== "true") problems.push(`${job.id}: a failed first checkout ends the job`);
      const id = keyOf(step, "id");
      if (!id || !next || !isCheckout(next) || keyOf(next, "if") !== `steps.${id}.outcome == 'failure'`)
        problems.push(`${job.id}: a checkout is not tried again by the step after it`);
      else if (keyOf(step, "uses") !== keyOf(next, "uses") || withOf(step) !== withOf(next))
        problems.push(`${job.id}: the second checkout is not the first one's`);
    }
    // A second try is worth nothing in a job whose own limit ends it.
    const whole = /^ {4}timeout-minutes: (\d+)$/m.exec(job.text)?.[1];
    if (whole && Number(whole) <= limits) problems.push(`${job.id}: its ${whole} minutes end its checkouts' ${limits}`);
  }
  return problems;
}

const HOT = readdirSync(WORKFLOWS).filter((file) => file.endsWith(".yml") && hot(read(file)));

test("the workflows a merge can wait on are found", () => {
  for (const file of ["ci.yml", "docs.yml", "stories.yml"]) assert.ok(HOT.includes(file), file);
  assert.ok(!HOT.includes("release.yml"), "release.yml runs once a merge is on main");
});

for (const file of HOT) {
  test(`${file} ends a stalled checkout within minutes and tries it once more`, () => {
    const text = read(file);
    const written = text.split("\n").filter((line) => /^\s*(- )?uses: actions\/checkout@/.test(line)).length;
    assert.equal(jobsOf(text).flatMap(stepsOf).filter(isCheckout).length, written, "every checkout is read");
    assert.deepEqual(checkoutProblems(text), []);
  });
}
