// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { BranchChanged, PlaneId, WatchedBranch, WhatChanged } from "../bindings";
import { ProjectShownProvider } from "../projectShown";
import { PieceDiffTab } from "./PieceDiff";

/**
 * **A comparison's tab listens to its own branch** (#1189): with no explorer row open and no
 * other listener, it is still told when its branch moves.
 */

const PLANE = "/plane" as unknown as PlaneId;
const CUT = { workspace: "alpha", repo: "svc", piece: "fix-it" };
const MINE = { plane: PLANE, ...CUT };

const SHOWN: WhatChanged = {
  mark: "changed",
  from: null,
  uncommitted: true,
  base: "main",
  diff: {
    kind: "text",
    base: "one\n",
    head: "ONE\n",
    hunks: [{ oldStart: 1, oldLines: 1, newStart: 1, newLines: 1 }],
  },
  stamp: "drawn",
  checks: {
    sets: [],
    onLines: [],
    outside: [],
    elsewhere: [],
    moreOnLines: 0,
    moreOutside: 0,
    moreElsewhere: 0,
    trouble: null,
    faults: [],
  },
  sinceTurnEnded: false,
};

afterEach(() => {
  cleanup();
  clearMocks();
});

function core() {
  const watched: WatchedBranch[][] = [];
  let reads = 0;
  mockIPC(
    (cmd, args) => {
      if (cmd === "branch_watch") {
        watched.push((args as { branches: WatchedBranch[] }).branches);
        return null;
      }
      if (cmd === "what_changed") {
        reads += 1;
        return SHOWN;
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return { watched, reads: () => reads };
}

const moved = () => act(() => emit("branch-changed", { branches: [MINE] } satisfies BranchChanged));

const settle = () => act(() => new Promise<void>((done) => setTimeout(done, 40)));

describe("a comparison's tab, alone", () => {
  it("has its branch listened to, and lets go as it closes", async () => {
    const { watched, reads } = core();
    const { unmount } = render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);

    await screen.findByTestId("merge-viewer");
    expect(watched).toEqual([[MINE]]);
    expect(reads()).toBe(1);

    unmount();
    await waitFor(() => expect(watched.at(-1)).toEqual([]));
  });

  it("reads nothing while its project is behind, and once as it comes back", async () => {
    const { reads } = core();
    const tab = (shown: boolean) => (
      <ProjectShownProvider value={shown}>
        <PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />
      </ProjectShownProvider>
    );
    const { rerender } = render(tab(true));
    await screen.findByTestId("merge-viewer");

    rerender(tab(false));
    await moved();
    await moved();
    await settle();
    expect(reads()).toBe(1);

    rerender(tab(true));
    await waitFor(() => expect(reads()).toBe(2));
    await settle();
    expect(reads()).toBe(2);
  });

  it("spaces its reads while its branch keeps moving, and ends on the last move", async () => {
    const { reads } = core();
    render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);
    await screen.findByTestId("merge-viewer");

    for (let i = 0; i < 5; i++) {
      await moved();
      await settle();
    }
    expect(reads()).toBe(2);

    await waitFor(() => expect(reads()).toBe(3), { timeout: 3_000 });
  });
});
