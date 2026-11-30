// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

/**
 * **Records a window bench spec's cases in `file`, beside what an earlier attempt of the same
 * run recorded there** (run 46358494406), and answers with every case the file then holds.
 *
 * WebdriverIO runs a failed spec file again in a new worker (`specFileRetries`), and each
 * attempt's `after` records what that attempt measured. Written whole, a retry that measured
 * nothing took the place of a case the first attempt had measured. So a case is kept until an
 * attempt measures it again, and then it is that attempt's: a retried pass is recorded once.
 * `file` is in the run's own folder (`tools/bench.mjs`'s `CHARTER_BENCH_OUT`), so nothing from
 * another run is kept.
 *
 * @param {string} file
 * @param {{ arm: string, spec: string }} which
 * @param {Record<string, unknown>} results
 * @returns {Record<string, unknown>}
 */
export function recordCases(file, { arm, spec }, results) {
  const earlier = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")).results : {};
  const all = { ...earlier, ...results };
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${JSON.stringify({ arm, spec, results: all }, null, 2)}\n`);
  return all;
}
