// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";

/**
 * **A job that never finishes gives the window's one job back** (run 46358494406). Its pane
 * switch's `split` waited for a pane that never opened, the driver gave up after its ten
 * minutes, and the job went on holding the window: the spec file's retry, and every test in
 * it, was refused with "a job is already running". A job ends by the time it is given, as the
 * driver's wait does, and says so; the next job then runs.
 */

let bench: typeof Bench;

beforeEach(async () => {
  vi.stubEnv("VITE_E2E", "1");
  vi.resetModules();
  bench = await import("./bench");
  bench.attach();
});

afterEach(() => {
  vi.unstubAllEnvs();
  document.body.replaceChildren();
});

/** A Split right that splits nothing, as the bench's plane, which declares no harness, has it. */
function aSplitThatOpensNothing(): void {
  const button = document.createElement("button");
  button.textContent = "Split right";
  document.body.append(button);
}

async function settled(seam: Bench.Bench, withinMs = 3_000) {
  const until = performance.now() + withinMs;
  while (performance.now() < until) {
    const state = seam.poll();
    if (!state.running) return state;
    await new Promise((next) => setTimeout(next, 20));
  }
  return seam.poll();
}

it("ends a job that has not finished in the time it was given, and says so", async () => {
  aSplitThatOpensNothing();
  const seam = window.charterBench as Bench.Bench;

  seam.begin({ kind: "split", direction: "Split right", sentinel: "NEVER" }, 200);
  const state = await settled(seam);

  expect(state.running).toBe(false);
  expect(state.trouble).toMatch(/split did not finish within 200 ms/);
});

it("runs the next job once one has run out of time", async () => {
  aSplitThatOpensNothing();
  const seam = window.charterBench as Bench.Bench;
  seam.begin({ kind: "split", direction: "Split right", sentinel: "NEVER" }, 200);
  await settled(seam);

  // A job of its own, and its own answer: here, that there is no pane to count the draws of.
  expect(() => seam.begin({ kind: "draw rate", ms: 10 }, 1_000)).not.toThrow();
  const next = await settled(seam);

  expect(next).toMatchObject({ running: false, trouble: "no pane is showing session undefined" });
});

it("gives the window back when a job fails", async () => {
  const seam = window.charterBench as Bench.Bench;

  seam.begin({ kind: "split", direction: "Split right", sentinel: "NEVER" }, 1_000);
  const failed = await settled(seam);
  expect(failed.trouble).toMatch(/no button called "Split right"/);

  expect(() => seam.begin({ kind: "draw rate", ms: 10 }, 1_000)).not.toThrow();
});

it("says a split opened no pane, rather than waiting out the job's time for one", async () => {
  aSplitThatOpensNothing();
  const seam = window.charterBench as Bench.Bench;

  seam.begin({ kind: "split", direction: "Split right", sentinel: "NEVER", patienceMs: 100 });
  const state = await settled(seam);

  expect(state.trouble).toMatch(/Split right opened no pane/);
});
