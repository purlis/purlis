// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { describe, test } from "node:test";

import { OUTLIER_MS, barLines, workStartBar } from "./work-start-bar.mjs";

// Every fixture here is made by hand: a real slow log is the person's, and private.

const started = (release, ms, at = 1) => JSON.stringify({ kind: "work_start", ms, at, release });
const log = (...lines) => `${lines.join("\n")}\n`;

describe("the Work view's outcome bar (W8, #737, QA-16)", () => {
  test("reports the median of each release's samples, oldest release first", () => {
    const bar = workStartBar(
      log(
        started("0.10.0", 9_000),
        started("0.5.3", 90_000),
        started("0.5.3", 20_000),
        started("0.5.3", 30_000),
        started("0.10.0", 12_000),
      ),
    );

    // An even count's median is the mean of the middle two; the slow sample does not move it.
    assert.deepEqual(bar, [
      { release: "0.5.3", median_ms: 30_000, n: 3, over: 0 },
      { release: "0.10.0", median_ms: 10_500, n: 2, over: 0 },
    ]);
  });

  test("reads only its own lines: another kind's, one cut short and one with no time are passed over", () => {
    const bar = workStartBar(
      log(
        JSON.stringify({ kind: "answer", command: "work_model", ms: 5_000, at: 1, hot: 0 }),
        JSON.stringify({ kind: "work_start", at: 1, release: "0.5.3" }),
        JSON.stringify({ kind: "work_start", ms: 7_000, at: 1 }),
        started("0.5.3", 20_000),
        '{"kind":"work_start","ms":1',
      ),
    );

    assert.deepEqual(bar, [{ release: "0.5.3", median_ms: 20_000, n: 1, over: 0 }]);
  });

  test("says the line the release form asks for, for one release or for each", () => {
    const bar = workStartBar(log(started("0.5.2", 61_000), started("0.5.3", 42_400)));

    assert.deepEqual(barLines(bar, "0.5.3"), [
      "FW-9: median 42.4 s from opening the Work view to a started chat (0.5.3, 1 start)",
    ]);
    assert.equal(barLines(bar).length, 2);
  });

  test("leaves a start over 30 min out of the median, and counts it apart", () => {
    // A window left for hours with the view in front, then a chat started (#9523).
    const bar = workStartBar(
      log(
        started("0.5.3", 20_000),
        started("0.5.3", 4 * 3_600_000),
        started("0.5.3", 40_000),
        started("0.5.3", OUTLIER_MS),
      ),
    );

    // 30 min itself is a sample; only a start over it is left out.
    assert.deepEqual(bar, [{ release: "0.5.3", median_ms: 40_000, n: 3, over: 1 }]);
    assert.deepEqual(barLines(bar, "0.5.3"), [
      "FW-9: median 40.0 s from opening the Work view to a started chat " +
        "(0.5.3, 3 starts; 1 over 30 min left out)",
    ]);
  });

  test("says a release whose every start was over 30 min was not measured", () => {
    const bar = workStartBar(log(started("0.5.3", 2 * 3_600_000)));

    assert.deepEqual(bar, [{ release: "0.5.3", median_ms: null, n: 0, over: 1 }]);
    assert.deepEqual(barLines(bar, "0.5.3"), [
      "FW-9: not measured in 0.5.3: its 1 start took over 30 min, each left out",
    ]);
  });

  test("says a release with no sample was not measured, never a time of 0", () => {
    assert.deepEqual(barLines(workStartBar(""), "0.5.3"), [
      "FW-9: not measured in 0.5.3: no chat was started from the Work view",
    ]);
    assert.deepEqual(barLines(workStartBar("")), [
      "FW-9: not measured: no chat was started from the Work view",
    ]);
  });
});
