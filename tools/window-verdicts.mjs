// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// What the window's rows say against their budgets, as `tools/bench.mjs` prints them after the
// numbers (FR-27, row L9).
//
// A bench spec that holds a release absolute row records the row with `met` and then fails
// when it is missed (`app/e2e/bench/projects.bench.ts`). `bench.mjs` keeps a failed spec as
// `<file> failed` beside whatever it recorded, so without this a miss and a crash read the
// same. A row's `met` decides; a failed spec with no row carrying `met` is the crash.

const FAILED = " failed";

/**
 * One line per verdict, in the order the run recorded them.
 *
 * @param window `results.window`: each arm's specs, by the name each spec recorded under, plus
 *   `<file>.bench.ts failed` and `<file>.bench.ts skipped` entries.
 * @returns lines such as `webgl projects › project switch: met (p95 171 ms, budget 200 ms)`.
 */
export function windowVerdicts(window) {
  const lines = [];
  for (const [arm, specs] of Object.entries(window ?? {})) {
    const judged = new Set();
    for (const [spec, rows] of Object.entries(specs)) {
      if (typeof rows !== "object" || rows === null) continue;
      for (const [row, one] of Object.entries(rows)) {
        if (typeof one?.met !== "boolean") continue;
        judged.add(spec);
        if (one.evidence === true) {
          lines.push(...evidenceLines(`${arm} ${spec} › ${row}`, one));
          continue;
        }
        const numbers =
          typeof one.p95 === "number" && typeof one.budgetMs === "number"
            ? ` (p95 ${Math.round(one.p95)} ms, budget ${one.budgetMs} ms)`
            : "";
        lines.push(
          `${arm} ${spec} › ${row}: ${one.met ? "met" : "MISSED"}${numbers}`,
        );
      }
    }
    for (const [key, trouble] of Object.entries(specs)) {
      if (!key.endsWith(FAILED)) continue;
      const file = key.slice(0, -FAILED.length);
      if (judged.has(file.replace(/\.bench\.ts$/, ""))) continue;
      lines.push(`${arm} ${file}: failed, no verdict (${trouble})`);
    }
  }
  return lines;
}

/**
 * An evidence row's lines (ADR 0086, amended 2026-10-04 and 2026-11-27): within or missed, never
 * MISSED, since a miss is reported and the run does not fail for it; then what it read, a line a
 * phase (L16), or the window each summary counted over and a line a command (L17). A row of a
 * shape neither has keeps its verdict line and says so, so it costs no other row its lines.
 */
function evidenceLines(name, one) {
  const verdict = one.met ? "within" : "missed";
  if (Array.isArray(one.phases) && one.phases.every(isObject)) {
    return [
      `${name}: ${verdict}, evidence only (under ${one.budgetMs} ms)`,
      ...one.phases.map(
        (phase) =>
          `  ${phase.phase}: longest frame ${Math.round(phase.longestMs)} ms of ${phase.frames}` +
          (phase.met ? "" : ", missed"),
      ),
    ];
  }
  const summaries = one.summaries;
  if (
    !isObject(one.budget) ||
    !Array.isArray(summaries) ||
    !summaries.every(
      (summary) => isObject(summary) && Array.isArray(summary.commands),
    )
  ) {
    return [
      `${name}: ${verdict}, evidence only`,
      "  its row is of a shape this report does not read",
    ];
  }
  const head = `${name}: ${verdict}, evidence only (p50 under ${one.budget.p50Ms} ms, p99 under ${one.budget.p99Ms} ms)`;
  if (typeof one.trouble === "string")
    return [head, `  not measured: ${one.trouble}`];
  if (!one.measured)
    return [head, "  no answer summary was taken, so no read was measured"];
  return [
    head,
    ...summaries.flatMap((summary) => [
      `  over the phases, ${when(summary.since)} to ${when(summary.at)}:`,
      ...summary.commands.map(
        (read) =>
          `    ${read.command} (${read.class}): p50 ${read.p50Ms} ms, p99 ${read.p99Ms} ms of ${read.n}` +
          (read.met ? "" : ", missed"),
      ),
    ]),
  ];
}

function isObject(value) {
  return typeof value === "object" && value !== null;
}

/** A summary's `since` or `at` (ms since the epoch), as an ISO time in UTC. */
function when(ms) {
  return typeof ms === "number" && Number.isFinite(ms)
    ? new Date(ms).toISOString()
    : String(ms);
}

/**
 * The evidence rows a run missed, by `<arm> <spec> › <row>`, for `tools/bench.mjs`'s warnings:
 * an evidence row's miss is written down and warned of, and never fails the run.
 */
export function evidenceMissed(window) {
  const missed = [];
  for (const [arm, specs] of Object.entries(window ?? {})) {
    for (const [spec, rows] of Object.entries(specs)) {
      if (typeof rows !== "object" || rows === null) continue;
      for (const [row, one] of Object.entries(rows)) {
        if (one?.evidence === true && one.met === false)
          missed.push(`${arm} ${spec} › ${row}`);
      }
    }
  }
  return missed;
}
