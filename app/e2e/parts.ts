// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/**
 * **Which scenario specs a part of a split run runs** (#3615), for `wdio.conf.ts`.
 *
 * WebdriverIO's own `--shard` cuts the name-ordered list into parts of equal COUNT, and the specs
 * are far from equal in time: `panes`, `pane-warnings` and `project-switch` alone take 5.8 of the
 * run's 30 minutes on macOS, and they sit side by side. Four equal-count parts measured 4.6, 10.8,
 * 6.3 and 8.2 minutes (five runs of 2026-10-28), so the longest would barely have moved.
 *
 * So a part is the specs whose names fall between two CUTS, chosen by measured time: still a run
 * of neighbours in name order, as WebdriverIO's parts were, so no spec meets predecessors it has
 * never run after. A cut is a name, not a file: a spec added, renamed or removed lands in exactly
 * one part, and a cut never goes stale into a missing file. When a part grows past the others,
 * the `Annotate the slowest scenario specs` notices say which, and a cut moves.
 *
 * No spec needs a cut of its own: the Skill studio's draft specs once passed only after the
 * specs from `projects` on, which approved the profile their chats start on, and now approve it
 * themselves (#3562).
 *
 * **macOS's four parts are weighed, not cut** (#8823). The cuts of 2026-10-28 had drifted to
 * 19.4, 14.0, 10.5 and 10.2 minutes of specs by 2026-12-03, and the first part held main's
 * critical path. So the four parts are dealt from `spec-times.json`, each spec's median time on
 * macOS: longest first, each into the part with the least time so far, and a part then runs its
 * specs in name order. A part is no longer a run of neighbours, so a spec may meet predecessors
 * it has never run after, and a new spec or a new time deals them again. Every session starts
 * from a plane with no record in it and a drawn window of the default size (`wdio.conf.ts`), and
 * that is all a spec may rely on: one app process serves the whole part, so the sides, the
 * project in front and this machine's own project are what the spec before left. A spec sets
 * up what it needs of them itself, as `status-line`, `pane-crumbs` and `make-it-a-project` do
 * since the first dealt run met them otherwise. `node tools/spec-times.mjs` writes the file
 * again from main's green runs, and the cut follows it in a reviewed commit.
 */
const CUTS: Record<number, readonly string[]> = {
  // WebdriverIO's halves, as they cut 100 specs (Linux's two parts until 2026-11-11).
  2: ["projects"],
  // Linux's three parts: 15.4, 13.1 and 10.6 minutes of specs, the third with the single-app runs
  // (about 5 more), the median of four merge-queue runs on 2026-11-11. The two parts cut at
  // `projects` had grown to 28.6 and 10.6, once the `artifact-*` specs all landed in the first.
  // Each part starts at a spec already known to pass first in a fresh app: `pane-crumbs` did
  // not (its breadcrumb measured wide before any spec had drawn the window).
  3: ["pane-notices", "projects"],
};

/** Each spec's median seconds on macOS (`tools/spec-times.mjs`), which the four parts are dealt by. */
export const SPEC_TIMES: Readonly<Record<string, number>> = JSON.parse(
  readFileSync(join(dirname(fileURLToPath(import.meta.url)), "spec-times.json"), "utf8"),
);

/** The splits dealt by time rather than cut by name: macOS's. */
const WEIGHED = new Set([4]);

/**
 * `ordered` dealt into `n` parts by `times`: the longest spec first (the earlier name first
 * between equals), each into the part with the least time so far (the earlier part between
 * equals). A spec `times` has not measured weighs the middle one of those it has, so a new spec
 * counts as a typical one until the file is written again. The same files and times always give
 * the same parts.
 */
function dealt(ordered: readonly string[], n: number, times: Readonly<Record<string, number>>) {
  const known = Object.values(times).sort((a, b) => a - b);
  const typical = known.length ? known[Math.floor((known.length - 1) / 2)] : 1;
  const weight = (name: string) => times[name] ?? typical;
  const longestFirst = [...ordered].sort((a, b) => weight(b) - weight(a) || (a < b ? -1 : 1));
  const parts = Array.from({ length: n }, () => ({ seconds: 0, specs: [] as string[] }));
  for (const name of longestFirst) {
    const lightest = parts.reduce((least, part) => (part.seconds < least.seconds ? part : least));
    lightest.seconds += weight(name);
    lightest.specs.push(name);
  }
  return parts.map((part) => part.specs.sort());
}

/**
 * The spec files part `part` ("k/n") runs, in the order the app runs them; every file when
 * `part` is not given. `times` weighs the four macOS parts, `spec-times.json` unless a test
 * gives its own.
 */
export function specsOfPart(
  files: readonly string[],
  part: string | undefined,
  times: Readonly<Record<string, number>> = SPEC_TIMES,
): string[] {
  // By UTF-16 code unit, as WebdriverIO's list came: `skill-studio-drafts` before `skill-studio`.
  const ordered = [...files].sort();
  if (part === undefined) return ordered;
  const asked = /^(\d+)\/(\d+)$/.exec(part);
  if (!asked) throw new Error(`a part is k/n, not "${part}"`);
  const k = Number(asked[1]);
  const n = Number(asked[2]);
  const cuts = CUTS[n];
  if (!cuts && !WEIGHED.has(n)) throw new Error(`no cuts for ${n} parts: add them to e2e/parts.ts`);
  if (k < 1 || k > n) throw new Error(`there is no part ${k} of ${n}`);
  if (!cuts) return dealt(ordered, n, times)[k - 1];
  const from = k === 1 ? undefined : cuts[k - 2];
  const until = k === n ? undefined : cuts[k - 1];
  return ordered.filter(
    (name) => (from === undefined || name >= from) && (until === undefined || name < until),
  );
}
