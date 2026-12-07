// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The Repos view's read model in the window's types (#8131, R-283, R-284). `bindings.ts` carries
// core's own `reposmodel` types (D28.1); this fixture is written against them, so `tsc` refuses
// it when the bindings change shape, and it equals `reposModel.rows.json`, the snapshot core's serde writes, so the
// bindings cannot drift from the JSON the window is sent.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

import type { Busy, FolderRow, FolderState, RowWords } from "./bindings";
import { EVERY_STATE, at } from "./reposModelStates.testkit";

const SNAPSHOT = join(process.cwd(), "src", "reposModel.rows.json");

const hex8 = (n: number): string => n.toString(16).padStart(8, "0");

/** The words core made for each row of the snapshot, in its order: the window draws them and makes
 *  none (M1, R-285), so they are read from it, typed, never built here. */
const WORDS: RowWords[] = (JSON.parse(readFileSync(SNAPSHOT, "utf8")) as { words: RowWords }[]).map(
  (row) => row.words,
);

/** One branch row, as core's test builds it, its words still to come from core. */
function aRow(repo: string, n: number, state: FolderState): FolderRow {
  const branch = `fix-${n}`;
  return {
    id: `branch ${repo.length}:${repo}/${branch}`,
    kind: "branch",
    repo,
    piece: `${branch}-${hex8(n)}`,
    branch,
    path: `/plane/.worktrees/${repo}/${branch}`,
    title: null,
    state,
    reasons: [],
    size: { kind: "not_measured" },
    untouched_since: null,
    owner: null,
    last_commit: null,
    request: null,
    ahead: null,
    behind: null,
    changed: null,
    settling: null,
    busy: null,
    words: { name: "", short: null, second: null, clamp: 0, trail: null, act: null, tip: [] },
    working: null,
    stale: false,
  };
}

const EVERY_BUSY: Busy[] = [
  "restoring",
  "clearing",
  "forgetting",
  "putting_back",
  "cutting",
  "cloning",
  "starting",
];

const FULL: FolderRow = {
  ...aRow("web", 99, { kind: "unfinished" }),
  kind: "detached",
  id: "detached 3:web/probe-1a2b",
  branch: null,
  piece: "probe-1a2b",
  path: "/plane/.worktrees/web/probe-1a2b",
  title: "Probe the cache",
  reasons: [
    {
      kind: "uncommitted",
      in_window: "Has uncommitted changes (`a.md`). Commit or discard them.",
      next_step: null,
      act: { kind: "offer", of: "commit" },
    },
  ],
  size: { kind: "known", total: 1.4e9, build_outputs: 9e8, measured_at: at(10), stale: false },
  untouched_since: at(-86_400),
  owner: { kind: "request", of: 8015 },
  last_commit: { sha: "9f31e19d", subject: "Retry once", at: at(-3_600) },
  request: { number: 8015, open: true },
  ahead: 2,
  behind: 3,
  changed: 1,
  settling: at(30),
  words: {
    name: "Probe the cache",
    short: "Held by “Probe”",
    second: "Has uncommitted changes.",
    clamp: 2,
    trail: "3 behind",
    act: { kind: "start_anyway", of: { task: 12 } },
    tip: ["↑2 ↓3 on main"],
  },
  working: { kind: "idle", dormant_in_days: 4 },
};

describe("the Repos view's model in bindings.ts", () => {
  it("types every folder state and busy row as core serializes them", () => {
    // Core made a name for every row it built.
    expect(WORDS.every((words) => words.name.length > 0)).toBe(true);
    const rows: FolderRow[] = [
      ...EVERY_STATE.map((state, n) => aRow("purlis", n, state)),
      ...EVERY_BUSY.map((busy, n) => ({ ...aRow("web", n, { kind: "unfinished" }), busy })),
    ].map((row, n) => ({ ...row, words: WORDS[n] }));
    rows.push(FULL);
    const serialized: unknown = JSON.parse(readFileSync(SNAPSHOT, "utf8"));
    expect(rows).toEqual(serialized);
  });
});
