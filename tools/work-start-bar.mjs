// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The Work view's outcome bar, per release** (W8, #737; QA-16, V12): the median time from
// opening the Work view to a chat started on one of its items, measured in dogfood.
//
// It reads the `work_start` lines of the app's slow log (`slow.jsonl`, `app/src/workStart.ts`),
// which stays on the machine that wrote it: whoever fills the release checklist runs this there
// and pastes the line into its "Outcome bars" field (CONTRIBUTING.md, "Releases"). What
// is printed is a release, a time and a count, never an item or a chat.
//
// A dev build counts towards the release it becomes, whose version it carries.
//
// A start over `OUTLIER_MS` is left out of the median and counted apart (#9523): the timer
// restarts when the window is focused again, but a start can still follow a long wait the
// window never saw, such as a person away with it in front.
//
//   node tools/work-start-bar.mjs <slow.jsonl> [<version>]

import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

/** A start that took longer than this is counted apart, not in the median: 30 min. */
export const OUTLIER_MS = 30 * 60 * 1000;

/** The middle of `samples`, or the mean of the two in the middle of an even count. */
function medianOf(samples) {
  const ordered = [...samples].sort((a, b) => a - b);
  const above = Math.floor(ordered.length / 2);
  return ordered.length % 2 === 1
    ? ordered[above]
    : (ordered[above - 1] + ordered[above]) / 2;
}

/**
 * The bar of each release that a slow log's `text` has samples of, oldest release first:
 * `[{ release, median_ms, n, over }]`, with `n` the samples the median is of and `over` those
 * over {@link OUTLIER_MS}, left out of it. `median_ms` is `null` where every one was over.
 */
export function workStartBar(text) {
  const samples = new Map();
  for (const line of text.split("\n")) {
    let row;
    try {
      row = JSON.parse(line);
    } catch {
      // A line cut short by a write in progress, or the empty one after the last newline.
      continue;
    }
    if (row?.kind !== "work_start") continue;
    if (typeof row.ms !== "number" || typeof row.release !== "string") continue;
    samples.set(row.release, [...(samples.get(row.release) ?? []), row.ms]);
  }
  return [...samples]
    .sort(([a], [b]) => a.localeCompare(b, "en", { numeric: true }))
    .map(([release, all]) => {
      const kept = all.filter((ms) => ms <= OUTLIER_MS);
      return {
        release,
        median_ms: kept.length === 0 ? null : medianOf(kept),
        n: kept.length,
        over: all.length - kept.length,
      };
    });
}

/** The bar as the release form takes it: a line for `release`, or one for each without it. */
export function barLines(bar, release) {
  const asked =
    release === undefined ? bar : bar.filter((one) => one.release === release);
  if (asked.length === 0) {
    const where = release === undefined ? "" : ` in ${release}`;
    return [
      `FW-9: not measured${where}: no chat was started from the Work view`,
    ];
  }
  const minutes = OUTLIER_MS / 60_000;
  const starts = (n) => `${n} ${n === 1 ? "start" : "starts"}`;
  return asked.map(({ release, median_ms, n, over }) => {
    if (median_ms === null) {
      return (
        `FW-9: not measured in ${release}: its ${starts(over)} took over ${minutes} min, ` +
        "each left out"
      );
    }
    const apart = over === 0 ? "" : `; ${over} over ${minutes} min left out`;
    return (
      `FW-9: median ${(median_ms / 1000).toFixed(1)} s from opening the Work view to a started ` +
      `chat (${release}, ${starts(n)}${apart})`
    );
  });
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [log, release] = process.argv.slice(2);
  if (log === undefined) {
    console.error(
      "usage: node tools/work-start-bar.mjs <slow.jsonl> [<version>]",
    );
    process.exit(2);
  }
  const bar = workStartBar(readFileSync(log, "utf8"));
  for (const line of barLines(bar, release)) console.log(line);
}
