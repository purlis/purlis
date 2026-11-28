// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **git's merge driver for github-action-benchmark's `data.js`** (#8041), which
// `tools/benchmarks-push.sh` names for the rebase of a point over another writer's. Two runs that
// write the same data set (two legs of stress.yml, or two runs of one record job) each append a
// point to it, so a line merge clashes where nothing does: the merge keeps every point of both
// sides, each name's points in the order they were taken (by `date`, the time the action
// recorded each), and the later `lastUpdate`.
//
//   node tools/benchmarks-data-merge.mjs <base> <ours> <theirs>    as git's `%O %A %B`; the base is not read
//
// It writes the merge over `<ours>`, as git asks. A side that is not the action's data exits 1,
// and git leaves the file as a clash for the script to name.
import { readFileSync, writeFileSync } from "node:fs";

const PREFIX = "window.BENCHMARK_DATA = ";

/** A `data.js`'s data, or null for an empty file (a data set new on both sides). */
function parse(text) {
  if (text.trim() === "") return null;
  if (!text.startsWith(PREFIX)) throw new Error("not github-action-benchmark's data.js");
  return JSON.parse(text.slice(PREFIX.length));
}

/** A point's identity: the commit it measured and when. */
const key = (point) => `${point.commit?.id}\u0000${point.date}`;

/**
 * Both sides' points, by name, each name's points once and in the order they were taken. The
 * base is not read: every point either side keeps is kept, and one both dropped (the action's
 * `max-items-in-chart`) stays dropped.
 */
function merge(ours, theirs) {
  const sides = [ours, theirs].filter(Boolean);
  const entries = {};
  for (const side of sides) {
    for (const [name, points] of Object.entries(side.entries ?? {})) {
      const into = (entries[name] ??= []);
      const seen = new Set(into.map(key));
      for (const point of points) if (!seen.has(key(point))) into.push(point);
    }
  }
  for (const points of Object.values(entries)) points.sort((a, b) => a.date - b.date);
  return {
    ...sides[0],
    lastUpdate: Math.max(...sides.map((side) => side.lastUpdate ?? 0)),
    entries,
  };
}

const [, oursPath, theirsPath] = process.argv.slice(2);
try {
  const [ours, theirs] = [oursPath, theirsPath].map((p) => parse(readFileSync(p, "utf8")));
  writeFileSync(oursPath, PREFIX + JSON.stringify(merge(ours, theirs), null, 2));
} catch (error) {
  process.stderr.write(`benchmarks-data-merge: ${error.message}\n`);
  process.exit(1);
}
