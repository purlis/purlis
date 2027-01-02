// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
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
  vi.useRealTimers();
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
    vi.useFakeTimers();

    for (let i = 0; i < 5; i++) await moved();
    await act(() => vi.advanceTimersByTimeAsync(500));
    expect(reads()).toBe(2);

    await act(() => vi.advanceTimersByTimeAsync(1_000));
    expect(reads()).toBe(3);
    await act(() => vi.advanceTimersByTimeAsync(5_000));
    expect(reads()).toBe(3);
  });

  it("is still told beside another tab on its branch, and after that one closes", async () => {
    const { watched, reads } = core();
    const tabs = (both: boolean) => (
      <>
        <PieceDiffTab key="lib" plane={PLANE} cut={CUT} path="src/lib.rs" />
        {both && <PieceDiffTab key="main" plane={PLANE} cut={CUT} path="src/main.rs" />}
      </>
    );
    const { rerender } = render(tabs(true));
    await waitFor(() => expect(reads()).toBe(2));
    await settle();
    expect(watched.at(-1)).toEqual([MINE]);

    rerender(tabs(false));
    await settle();
    expect(watched.at(-1)).toEqual([MINE]);
    await moved();
    await waitFor(() => expect(reads()).toBe(3));
  });
});

/** The core, whose comparison can change, can wait, and whose discard finds the file stale. */
function changing() {
  let shown = SHOWN;
  let slow = false;
  let reads = 0;
  const waiting: (() => void)[] = [];
  const discarded: unknown[] = [];
  let refusing = false;
  /** What a discard answers, once `release` lets it; `undefined` finds the file stale at once. */
  let done: WhatChanged | undefined;
  mockIPC(
    (cmd, args) => {
      if (cmd === "what_changed") {
        reads += 1;
        if (refusing) throw "the folder is gone";
        const now = shown;
        if (slow) return new Promise((done) => waiting.push(() => done(now)));
        return now;
      }
      if (cmd === "discard_hunk") {
        discarded.push(args);
        const now = done;
        if (now === undefined) return { kind: "stale" };
        return new Promise((answer) =>
          waiting.push(() => answer({ kind: "discarded", now, unrecorded: null, untold: [] })),
        );
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    reads: () => reads,
    discarded,
    write: (head: string) =>
      (shown = { ...SHOWN, stamp: head, diff: { ...SHOWN.diff, head } as WhatChanged["diff"] }),
    hold: () => (slow = true),
    refuse: () => (refusing = true),
    discards: (now: WhatChanged) => (done = now),
    release: () => act(async () => waiting.splice(0).forEach((done) => done())),
  };
}

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

describe("a comparison read again by itself", () => {
  it("says nothing of a read that is quickly over, and speaks of one that lasts", async () => {
    const core = changing();
    const { container } = render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);
    await screen.findByTestId("merge-viewer");
    vi.useFakeTimers();
    // Its place is in the file's toolbar and always there, so it moves and covers nothing.
    const place = container.querySelector(".piece-files-head .piece-file-again");
    expect(place).toBeEmptyDOMElement();

    core.hold();
    await moved();
    await wait(500);
    expect(screen.queryByText(/again…/)).toBeNull();

    await wait(600);
    expect(screen.getByText("Comparing again…")).toBe(place);
    // Not a line a reader is told of.
    expect(screen.queryByRole("status")).toBeNull();

    await core.release();
    expect(screen.queryByText(/again…/)).toBeNull();
  });
});

describe("the question of a file that changed on disk", () => {
  const ask = async () => {
    await userEvent.click(
      await screen.findByRole("button", { name: "Discard the change at line 1" }),
    );
    return screen.findByRole("alertdialog");
  };

  it("stays while the comparison reads the same", async () => {
    const core = changing();
    render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);
    const question = await ask();

    await moved();
    await waitFor(() => expect(core.reads()).toBe(2));
    await settle();

    expect(question).toBeInTheDocument();
    expect(within(question).getByRole("button", { name: "Overwrite" })).toBeInTheDocument();
  });

  it("closes when the comparison drawn changes, and says nothing was discarded", async () => {
    const core = changing();
    render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);
    await ask();

    core.write("TWO\n");
    await moved();

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(screen.getByText(/nothing was discarded/)).toBeInTheDocument();
    expect(core.discarded).toHaveLength(1);
  });

  it("closes when the comparison cannot be read again", async () => {
    const core = changing();
    render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);
    await ask();

    core.refuse();
    await moved();

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(screen.getByText(/nothing was discarded/)).toBeInTheDocument();
  });
});

describe("a discard answered after the branch was read again", () => {
  it("does not leave the comparison marked as being read again", async () => {
    const core = changing();
    const { container } = render(<PieceDiffTab plane={PLANE} cut={CUT} path="src/lib.rs" />);
    await screen.findByTestId("merge-viewer");
    core.discards(core.write("done\n"));

    await userEvent.click(screen.getByRole("button", { name: "Discard the change at line 1" }));
    await moved();
    await waitFor(() => expect(core.reads()).toBe(2));
    await settle();
    await core.release();
    await settle();

    expect(container.querySelector(".piece-file")).toHaveAttribute("aria-busy", "false");
    expect(core.reads()).toBe(2);
  });
});
