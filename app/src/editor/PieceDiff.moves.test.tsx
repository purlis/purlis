// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A diff read while its branch moves** (#11107): the comparison tab keeps the merge view it drew,
 * so what the person opened in it stays open. Each merge view made is counted, through a stand-in
 * that only counts and is the real one otherwise.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { BranchChanged, PlaneId, WhatChanged } from "../bindings";
import { PieceDiffTab } from "./PieceDiff";
import { gitHunks } from "./gitdiff.testkit";

const made = vi.hoisted(() => ({ views: 0 }));
vi.mock("@codemirror/merge", async (original) => {
  const real = await original<typeof import("@codemirror/merge")>();
  return {
    ...real,
    MergeView: class extends real.MergeView {
      constructor(config: ConstructorParameters<typeof real.MergeView>[0]) {
        super(config);
        made.views += 1;
      }
    },
  };
});

const PLANE = "/plane" as unknown as PlaneId;
const CUT = { workspace: "alpha", repo: "svc", piece: "fix-it" };

/** Two stretches of unchanged lines, each long enough to fold, around one changed line. */
const ABOVE = Array.from({ length: 20 }, (_, at) => `above ${at + 1}`);
const BELOW = Array.from({ length: 20 }, (_, at) => `below ${at + 1}`);
const file = (...lines: string[]) => [...lines, ""].join("\n");
const BASE = file(...ABOVE, "old", ...BELOW);
const HEAD = file(...ABOVE, "new", ...BELOW);

type Checks = WhatChanged["checks"];
const NO_CHECKS: Checks = {
  sets: [],
  onLines: [],
  outside: [],
  elsewhere: [],
  moreOnLines: 0,
  moreOutside: 0,
  moreElsewhere: 0,
  trouble: null,
  faults: [],
};
const resultAt = (line: number): Checks => ({
  ...NO_CHECKS,
  onLines: [
    {
      tool: "eslint",
      outOfDate: false,
      severity: "error",
      path: "src/lib.rs",
      line,
      shownAt: line,
      rule: "no-undef",
      message: "x is not defined",
    },
  ],
});

/** What the core answers for `head`, made afresh each time, as each answer over IPC is. */
const comparison = (head: string, checks = NO_CHECKS): WhatChanged => ({
  mark: "changed",
  from: null,
  uncommitted: true,
  base: "main",
  diff: { kind: "text", base: BASE, head, hunks: gitHunks(BASE, head) },
  stamp: "drawn",
  checks: structuredClone(checks),
  sinceTurnEnded: false,
});

let answer: () => WhatChanged;
let asks = 0;
beforeEach(() => {
  made.views = 0;
  asks = 0;
  mockIPC(
    (cmd) => {
      if (cmd !== "what_changed") throw new Error(`unexpected ${cmd}`);
      asks += 1;
      return answer();
    },
    { shouldMockEvents: true },
  );
});
afterEach(() => {
  cleanup();
  clearMocks();
});

const folds = () =>
  [...document.querySelectorAll(".cm-merge-b .cm-collapsedLines")].map((one) => one.textContent);
const changedLines = () =>
  [...document.querySelectorAll(".cm-merge-b .cm-changedLine")].map((one) => one.textContent);
const drawnLines = () =>
  [...document.querySelectorAll(".cm-merge-b .cm-line")].map((one) => one.textContent);

/** The tab, drawn, with the fold above the change opened, as a person opens it. */
async function readWithTheFirstFoldOpen() {
  render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);
  await waitFor(() => expect(folds()).toEqual(["17 unchanged lines", "18 unchanged lines"]));
  fireEvent.click(document.querySelectorAll(".cm-merge-b .cm-collapsedLines")[0]);
  expect(folds()).toEqual(["18 unchanged lines"]);
  expect(made.views).toBe(1);
}

/** The branch moves, and the tab has the core's new answer. */
async function theBranchMoves() {
  const before = asks;
  await act(() =>
    emit("branch-changed", { branches: [{ plane: PLANE, ...CUT }] } satisfies BranchChanged),
  );
  await waitFor(() => expect(asks).toBe(before + 1));
  await waitFor(() => expect(screen.queryByText(/again…/)).toBeNull());
}

describe("a diff read while its branch moves (#11107)", () => {
  it("is left as it is by an answer that is the same", async () => {
    answer = () => comparison(HEAD, resultAt(21));
    await readWithTheFirstFoldOpen();

    await theBranchMoves();
    await theBranchMoves();

    expect(made.views).toBe(1);
    expect(folds()).toEqual(["18 unchanged lines"]);
    expect(drawnLines()).toContain("above 1");
  });

  it("takes a different answer in place, with the fold that was opened still open", async () => {
    answer = () => comparison(HEAD);
    await readWithTheFirstFoldOpen();

    const next = file(...ABOVE, "newer", "and one more", ...BELOW);
    answer = () => comparison(next);
    await theBranchMoves();

    expect(changedLines()).toEqual(["newer", "and one more"]);
    expect(made.views).toBe(1);
    expect(folds()).toEqual(["18 unchanged lines"]);
    expect(drawnLines()).toContain("above 1");
  });
});
