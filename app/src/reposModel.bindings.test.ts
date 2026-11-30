// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The Repos view's read model in the window's types (#8131, R-283, R-284). `bindings.ts` carries
// core's own `reposmodel` types (D28.1); this fixture is written against them, so `tsc` refuses
// it when the bindings change shape, and it equals the snapshot core's serde writes, so the
// bindings cannot drift from the JSON the window is sent.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

import type { Busy, FolderRow, FolderState } from "./bindings";

const SNAPSHOT = join(
  process.cwd(),
  "..",
  "crates",
  "purlis-core",
  "src",
  "reposmodel",
  "snapshots",
  "every_state_and_busy.json",
);

const at = (seconds: number): string =>
  new Date((1_764_000_000 + seconds) * 1000).toISOString().replace(".000Z", "Z");

const hex8 = (n: number): string => n.toString(16).padStart(8, "0");

/** One branch row, as core's test builds it. */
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
    words: { name: branch, short: null, second: null, clamp: 1, trail: null, act: null, tip: [] },
    working: null,
  };
}

const EVERY_STATE: FolderState[] = [
  { kind: "not_read" },
  {
    kind: "needs_you",
    of: [
      { kind: "conflict", request: 8015 },
      { kind: "check_failed", request: 8016, check: "rust", at: at(0) },
      { kind: "behind_dirty", behind: 3, changed: 2 },
      { kind: "unwired", layer: "skills" },
      { kind: "merge_waiting", request: 8017 },
    ],
  },
  { kind: "working" },
  { kind: "unfinished" },
  { kind: "finished", of: { kind: "due" } },
  { kind: "finished", of: { kind: "proposed", of: { kind: "turned_off", of: { by: "local" } } } },
  { kind: "finished", of: { kind: "proposed", of: { kind: "setting_unsaved", of: "full" } } },
  { kind: "finished", of: { kind: "not_worked_in", of: { restored: true } } },
  { kind: "finished", of: { kind: "young", of: { until: at(86_400), restored: false } } },
  { kind: "finished", of: { kind: "held", of: { by: "Fix the merge queue" } } },
  { kind: "finished", of: { kind: "other_disk" } },
  { kind: "finished", of: { kind: "retrying", of: 2 } },
  { kind: "finished", of: { kind: "failed", of: { kind: "no_permission", of: "/x" } } },
  {
    kind: "finished",
    of: {
      kind: "set_aside",
      of: { why: { kind: "could_not_finish", of: { kind: "disk_full" } }, path: "/trash/01J" },
    },
  },
  { kind: "removing", of: { by_you: true } },
  { kind: "dormant", of: { has_folder: false } },
  { kind: "gone" },
];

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
    const rows: FolderRow[] = [
      ...EVERY_STATE.map((state, n) => aRow("purlis", n, state)),
      ...EVERY_BUSY.map((busy, n) => ({ ...aRow("web", n, { kind: "unfinished" }), busy })),
      FULL,
    ];
    const serialized: unknown = JSON.parse(readFileSync(SNAPSHOT, "utf8"));
    expect(rows).toEqual(serialized);
  });
});
