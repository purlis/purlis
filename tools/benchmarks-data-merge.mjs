// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **git's merge driver for github-action-benchmark's `data.js`** (#8041), which
// `tools/benchmarks-push.sh` names for the rebase of a point over another writer's. Two runs that
// write the same data set (two legs of stress.yml, or two runs of one record job) each append a
// point to it, so a line merge clashes where nothing does: the merge keeps each point either side
// added, drops each one either side removed (#8095), every one of them where a side emptied the
// file (#8099), puts each name's points in the order they were taken (by `date`, the time the
// action recorded each), and keeps the later `lastUpdate`.
//
//   node tools/benchmarks-data-merge.mjs <base> <ours> <theirs> <path>    as git's `%O %A %B %P`
//
// It writes the merge over `<ours>`, as git asks. A side that is not the action's data, or a point
// with no date to order it by, exits 1 with a line naming the file and why, and git leaves the file
// as a clash. The line is an `::error::` of its own, or, where `BENCHMARKS_MERGE_REFUSALS` names a
// file, is added to that file for the script's one `::error::` to carry.
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";

const PREFIX = "window.BENCHMARK_DATA = ";

/**
 * A `data.js`'s data, or null for an empty file: a data set new on both sides or on one, or, where
 * the base had points, one emptied by hand, which removes every one of them (#8099).
 */
function parse(text) {
  if (text.trim() === "") return null;
  if (!text.startsWith(PREFIX)) throw new Error("it is not github-action-benchmark's data.js");
  return JSON.parse(text.slice(PREFIX.length));
}

/** A point's identity: the commit it measured and when. */
const key = (point) => `${point.commit?.id}\u0000${point.date}`;

/** Every point's key in a side, by name. */
const keys = (side) =>
  new Map(Object.entries(side?.entries ?? {}).map(([name, points]) => [name, new Set(points.map(key))]));

/**
 * Both sides' points, by name, each name's points once and in the order they were taken. A point
 * in the base that one side no longer has was removed there (the action's `max-items-in-chart`, or
 * a point purged by hand), so it stays removed: the merge of a removal and a keep is a removal.
 */
function merge(base, ours, theirs) {
  const sides = [ours, theirs].filter(Boolean);
  for (const side of sides) {
    for (const [name, points] of Object.entries(side.entries ?? {})) {
      const undated = points.find((point) => !Number.isFinite(point.date));
      if (undated) throw new Error(`a point of "${name}" (commit ${undated.commit?.id}) has no date to order it by`);
    }
  }
  const was = keys(base);
  // Both sides, an empty one too: a side with no points has removed every point of the base.
  const kept = [ours, theirs].map(keys);
  const removed = (name, k) => was.get(name)?.has(k) && kept.some((side) => !side.get(name)?.has(k));
  const entries = {};
  for (const side of sides) {
    for (const [name, points] of Object.entries(side.entries ?? {})) {
      const into = (entries[name] ??= []);
      const seen = new Set(into.map(key));
      for (const point of points) {
        const k = key(point);
        if (seen.has(k) || removed(name, k)) continue;
        into.push(point);
        seen.add(k);
      }
    }
  }
  for (const points of Object.values(entries)) points.sort((a, b) => a.date - b.date);
  return {
    ...sides[0],
    lastUpdate: Math.max(...sides.map((side) => side.lastUpdate ?? 0)),
    entries,
  };
}

const [basePath, oursPath, theirsPath, path = oursPath] = process.argv.slice(2);
try {
  const [base, ours, theirs] = [basePath, oursPath, theirsPath].map((p) => parse(readFileSync(p, "utf8")));
  writeFileSync(oursPath, PREFIX + JSON.stringify(merge(base, ours, theirs), null, 2));
} catch (error) {
  const refusal = `${path}: ${error.message}`;
  const refusals = process.env.BENCHMARKS_MERGE_REFUSALS;
  if (refusals) appendFileSync(refusals, `${refusal}\n`);
  else process.stdout.write(`::error title=Benchmark points not merged::${refusal}\n`);
  process.exit(1);
}
