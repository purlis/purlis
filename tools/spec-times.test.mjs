// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// What each macOS scenario spec took, read from the parts' job logs. Run with `node --test tools/`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { medianTimes, secondsOfLog } from "./spec-times.mjs";

const at = (seconds) =>
  new Date(Date.UTC(2026, 11, 3, 18, 0, seconds))
    .toISOString()
    .replace("Z", "0000Z");
const line = (seconds, cid, verb, spec) =>
  `${at(seconds)} [0-${cid}] ${verb} in undefined - file:///Users/runner/work/purlis/purlis/app/e2e/specs/${spec}`;

test("a spec takes from its start to the next spec's, so the session between them counts", () => {
  const log = [
    `${at(0)} ##[group]Run npm run e2e`,
    line(1, 0, "RUNNING", "activity.e2e.ts"),
    line(17, 0, "PASSED", "activity.e2e.ts"),
    line(21, 1, "RUNNING", "axe.e2e.ts"),
    `${at(30)} [0-1] something the spec said`,
    line(51, 1, "PASSED", "axe.e2e.ts"),
    line(55, 2, "RUNNING", "clones.e2e.ts"),
    line(58, 2, "PASSED", "clones.e2e.ts"),
    `${at(59)} Spec Files:	 3 passed, 3 total (100% completed) in 00:00:58`,
  ].join("\n");
  assert.deepEqual(secondsOfLog(log), {
    "activity.e2e.ts": 20,
    "axe.e2e.ts": 34,
    // The last spec has no next start: its own end, and the median gap after the others (4 s).
    "clones.e2e.ts": 7,
  });
});

test("a spec started again after a failure is charged both of its runs", () => {
  const log = [
    line(0, 0, "RUNNING", "flaky.e2e.ts"),
    line(10, 0, "FAILED", "flaky.e2e.ts"),
    line(12, 1, "RUNNING", "flaky.e2e.ts"),
    line(20, 1, "PASSED", "flaky.e2e.ts"),
    line(22, 2, "RUNNING", "after.e2e.ts"),
    line(30, 2, "PASSED", "after.e2e.ts"),
  ].join("\n");
  assert.deepEqual(secondsOfLog(log), {
    "flaky.e2e.ts": 22,
    "after.e2e.ts": 10,
  });
});

test("a log with no spec in it has no times", () => {
  assert.deepEqual(secondsOfLog("nothing ran\n"), {});
});

test("each spec's time is the median of the runs it ran in, rounded, in name order", () => {
  const merged = medianTimes([
    { "b.e2e.ts": 10, "a.e2e.ts": 5 },
    { "b.e2e.ts": 30, "a.e2e.ts": 6 },
    { "b.e2e.ts": 11, "c.e2e.ts": 2.4 },
    { "a.e2e.ts": 8 },
  ]);
  assert.deepEqual(merged, { "a.e2e.ts": 6, "b.e2e.ts": 11, "c.e2e.ts": 2 });
  assert.deepEqual(Object.keys(merged), ["a.e2e.ts", "b.e2e.ts", "c.e2e.ts"]);
  // An even count takes the mean of the middle two, 5.5 here.
  assert.deepEqual(medianTimes([{ "a.e2e.ts": 4 }, { "a.e2e.ts": 7 }]), {
    "a.e2e.ts": 6,
  });
});
