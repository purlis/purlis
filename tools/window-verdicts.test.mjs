// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The window rows' verdicts as `tools/bench.mjs` prints them (FR-27, row L9). Run with
// `node --test tools/`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { evidenceMissed, windowVerdicts } from "./window-verdicts.mjs";

test("a row that carries `met` prints met or MISSED with its p95 and budget", () => {
  const lines = windowVerdicts({
    webgl: {
      projects: { "project switch": { budgetMs: 200, met: true, p95: 171.4 } },
      panes: { "pane switch": { budgetMs: 100, met: false, p95: 130 } },
    },
  });
  assert.deepEqual(lines, [
    "webgl projects › project switch: met (p95 171 ms, budget 200 ms)",
    "webgl panes › pane switch: MISSED (p95 130 ms, budget 100 ms)",
  ]);
});

test("a spec that failed and recorded no verdict says so, apart from a miss", () => {
  const lines = windowVerdicts({
    webgl: {
      "projects.bench.ts failed": "Error: npx wdio … failed: 1",
      burst: { "2 MB": { ms: 40 } },
    },
  });
  assert.deepEqual(lines, [
    "webgl projects.bench.ts: failed, no verdict (Error: npx wdio … failed: 1)",
  ]);
});

test("a failed spec whose record carries a verdict is that verdict, not a crash", () => {
  const lines = windowVerdicts({
    dom: {
      "projects.bench.ts failed": "Error: npx wdio … failed: 1",
      projects: { "project switch": { budgetMs: 200, met: false, p95: 240 } },
    },
  });
  assert.deepEqual(lines, [
    "dom projects › project switch: MISSED (p95 240 ms, budget 200 ms)",
  ]);
});

test("rows without a verdict, skipped specs and an empty run print nothing", () => {
  assert.deepEqual(
    windowVerdicts({
      webgl: {
        "load.bench.ts skipped": "the screen is locked",
        load: { x: { ms: 1 } },
      },
    }),
    [],
  );
  assert.deepEqual(windowVerdicts(undefined), []);
});

test("an evidence row says within or missed, evidence only, and never MISSED", () => {
  const lines = windowVerdicts({
    dom: {
      felt: {
        "L16 longest frame per phase": {
          evidence: true,
          budgetMs: 100,
          met: false,
          phases: [
            { phase: "L11", frames: 601, longestMs: 48.2, met: true },
            {
              phase: "plane-changed bursts",
              frames: 1800,
              longestMs: 140,
              met: false,
            },
          ],
        },
        "L17 window reads": {
          evidence: true,
          budget: { p50Ms: 50, p99Ms: 200 },
          measured: true,
          met: true,
          summaries: [
            {
              since: 1_793_000_000_000,
              at: 1_793_001_800_000,
              commands: [
                {
                  command: "sandbox_state",
                  class: "git",
                  n: 133,
                  p50Ms: 30,
                  p99Ms: 120,
                  met: true,
                },
              ],
            },
          ],
        },
      },
    },
  });
  assert.deepEqual(lines, [
    "dom felt › L16 longest frame per phase: missed, evidence only (under 100 ms)",
    "  L11: longest frame 48 ms of 601",
    "  plane-changed bursts: longest frame 140 ms of 1800, missed",
    "dom felt › L17 window reads: within, evidence only (p50 under 50 ms, p99 under 200 ms)",
    "  over the phases, 2026-10-26T07:33:20.000Z to 2026-10-26T08:03:20.000Z:",
    "    sandbox_state (git): p50 30 ms, p99 120 ms of 133",
  ]);
});

test("a read row with no summary says the run measured no read", () => {
  const lines = windowVerdicts({
    webgl: {
      felt: {
        "L17 window reads": {
          evidence: true,
          budget: { p50Ms: 50, p99Ms: 200 },
          measured: false,
          met: false,
          summaries: [],
        },
      },
    },
  });
  assert.deepEqual(lines, [
    "webgl felt › L17 window reads: missed, evidence only (p50 under 50 ms, p99 under 200 ms)",
    "  no answer summary was taken, so no read was measured",
  ]);
});

test("a read row whose summary could not be taken says why, as not measured", () => {
  const lines = windowVerdicts({
    webgl: {
      felt: {
        "L17 window reads": {
          evidence: true,
          budget: { p50Ms: 50, p99Ms: 200 },
          measured: false,
          met: false,
          summaries: [],
          trouble: "the last summary was not taken: no answer in 30 s",
        },
      },
    },
  });
  assert.deepEqual(lines, [
    "webgl felt › L17 window reads: missed, evidence only (p50 under 50 ms, p99 under 200 ms)",
    "  not measured: the last summary was not taken: no answer in 30 s",
  ]);
});

test("an evidence row of another shape keeps its verdict and costs no other row its lines", () => {
  const lines = windowVerdicts({
    dom: {
      felt: {
        "L16 longest frame per phase": {
          evidence: true,
          met: true,
          phases: [null],
        },
        "L17 window reads": { evidence: true, met: false, summaries: "none" },
        "L12 switch at 50 busy": { budgetMs: 100, met: true, p95: 80 },
      },
    },
  });
  assert.deepEqual(lines, [
    "dom felt › L16 longest frame per phase: within, evidence only",
    "  its row is of a shape this report does not read",
    "dom felt › L17 window reads: missed, evidence only",
    "  its row is of a shape this report does not read",
    "dom felt › L12 switch at 50 busy: met (p95 80 ms, budget 100 ms)",
  ]);
});

test("the evidence rows missed are named apart, for the run's warnings", () => {
  const missed = evidenceMissed({
    dom: {
      felt: {
        "L12 switch at 50 busy": { budgetMs: 100, met: false, p95: 130 },
        "L16 longest frame per phase": {
          evidence: true,
          budgetMs: 100,
          met: false,
          phases: [],
        },
        "L17 window reads": { evidence: true, met: true, summaries: [] },
      },
    },
  });
  assert.deepEqual(missed, ["dom felt › L16 longest frame per phase"]);
});
