// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A spec file's retry keeps what an earlier attempt measured** (run 46358494406). WebdriverIO
 * runs a failed spec file again in a new worker, whose `after` records only what that attempt
 * measured: the pane switch failed, the retry was refused every job, and its empty record took
 * the place of the tab switch the first attempt had measured. Every L2 row then read "not
 * recorded", the one that passed with them.
 */

import assert from "node:assert/strict";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { recordCases } from "./bench-record.mjs";

const tab = { samples: 10, p50: 41, samples_ms: [41] };
const pane = { samples: 10, p50: 12, samples_ms: [12] };

const fresh = () => join(mkdtempSync(join(tmpdir(), "bench-record-")), "dom-burst.json");
const read = (file) => JSON.parse(readFileSync(file, "utf8"));

test("a retry that measured nothing keeps the cases an earlier attempt measured", () => {
  const file = fresh();
  recordCases(file, { arm: "dom", spec: "burst" }, { "tab switch to a light tab": tab });
  recordCases(file, { arm: "dom", spec: "burst" }, {});

  assert.deepEqual(read(file), {
    arm: "dom",
    spec: "burst",
    results: { "tab switch to a light tab": tab },
  });
});

test("a case measured again by a retry is recorded once, as the retry measured it", () => {
  const file = fresh();
  recordCases(file, { arm: "dom", spec: "burst" }, { "tab switch to a light tab": { ...tab, p50: 99 } });
  recordCases(file, { arm: "dom", spec: "burst" }, {
    "tab switch to a light tab": tab,
    "pane switch to a light pane": pane,
  });

  assert.deepEqual(read(file).results, {
    "tab switch to a light tab": tab,
    "pane switch to a light pane": pane,
  });
});

test("answers with every case the file now holds", () => {
  const file = fresh();
  recordCases(file, { arm: "webgl", spec: "burst" }, { "tab switch to a light tab": tab });

  assert.deepEqual(recordCases(file, { arm: "webgl", spec: "burst" }, { "pane switch to a light pane": pane }), {
    "tab switch to a light tab": tab,
    "pane switch to a light pane": pane,
  });
});
