// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { letGoOfKeptTerminals } from "./keptTerminals";
import { SessionPane } from "./SessionPane";

/**
 * **Coming back to a tab of several panes starts none of their terminals** (#8820).
 *
 * Its panes are put back one after another, and each used to count its chat as shown by itself:
 * showing the first let go of the second's kept terminal, the second of the third's, and every
 * terminal of the tab started again, sent its history again.
 *
 * Held by counts (ADR 0086): each `watch_session` is a terminal started, and each
 * `unwatch_session` one let go of. With the real xterm.
 */

// The renderer loads WebGL code jsdom has no context for; the pane draws with the DOM meanwhile.
vi.mock("./renderer", async (real) => ({
  ...(await real<typeof import("./renderer")>()),
  draw: () => new Promise(() => {}),
}));

// jsdom has no `matchMedia`, and xterm asks it for the display's pixel ratio as it opens.
vi.stubGlobal("matchMedia", (query: string) => ({
  matches: false,
  media: query,
  addEventListener: () => {},
  removeEventListener: () => {},
  addListener: () => {},
  removeListener: () => {},
}));

/** The chats whose terminal was started, in order, and the ones whose was let go of. */
let started: number[] = [];
let released: number[] = [];

beforeEach(() => {
  started = [];
  released = [];
  mockIPC((cmd, args) => {
    const { session } = args as { session: number };
    if (cmd === "watch_session") {
      started.push(session);
      return { view: started.length, columns: 80, rows: 24, scrollback: 5000, newline: null };
    }
    if (cmd === "unwatch_session") released.push(session);
    return null;
  });
});

afterEach(() => {
  cleanup();
  // While this file's IPC mock still answers: letting go of a terminal closes its view.
  letGoOfKeptTerminals();
  clearMocks();
});

/** A window with one tab in front, whose panes show the chats of `tab`. A tab that has lost or
 *  gained a pane is the same tab, by its `name`: its other panes stay as they are. */
function windowOn(first: readonly number[]) {
  const drawn = (tab: readonly number[], name = tab.join()) => (
    <div key={name}>
      {tab.map((session) => (
        <SessionPane
          key={session}
          plane="/planes/one"
          session={session}
          focused={false}
          onFocus={() => {}}
        />
      ))}
    </div>
  );
  const view = render(drawn(first));
  /** Every pane of `tab` has a terminal in it, and each chat of it has been started. */
  const settled = (tab: readonly number[]) =>
    waitFor(() => {
      for (const session of tab) expect(started).toContain(session);
      const panes = screen.getAllByTestId("pane");
      expect(panes).toHaveLength(tab.length);
      for (const pane of panes) expect(pane.querySelector(".xterm")).not.toBeNull();
    });
  return {
    settled,
    show: async (tab: readonly number[], name?: string) => {
      view.rerender(drawn(tab, name));
      await settled(tab);
    },
  };
}

describe("a tab of several panes, left for another tab and come back to", () => {
  it.each([
    { panes: "two", tab: [1, 2] },
    { panes: "three", tab: [1, 2, 3] },
    { panes: "five", tab: [1, 2, 3, 4, 5] },
  ])("starts and lets go of no terminal of its $panes panes", async ({ tab }) => {
    const window = windowOn(tab);
    await window.settled(tab);
    await window.show([9]);
    await window.show(tab);
    await window.show([9]);
    await window.show(tab);

    expect(started).toEqual([...tab, 9]);
    expect(released).toEqual([]);
  });

  it("starts and lets go of none when the other tab has three panes too", async () => {
    const [one, two] = [
      [1, 2, 3],
      [4, 5, 6],
    ];
    const window = windowOn(one);
    await window.settled(one);
    for (const tab of [two, one, two, one]) await window.show(tab);

    expect(started).toEqual([...one, ...two]);
    expect(released).toEqual([]);
  });

  it("lets go of all of a tab's terminals once two more tabs were shown", async () => {
    const window = windowOn([1, 2, 3]);
    await window.settled([1, 2, 3]);
    await window.show([8]);
    expect(released).toEqual([]);
    await window.show([9]);

    // The tab just left is kept, and the three before it are more than the window holds beside.
    await waitFor(() => expect(released).toEqual([1, 2, 3]));
    await window.show([8]);
    expect(started).toEqual([1, 2, 3, 8, 9]);
  });

  it("keeps the tab before while a pane of the one in front is off the screen", async () => {
    const window = windowOn([1, 2, 3]);
    await window.settled([1, 2, 3]);
    await window.show([4, 5]);
    // Zoomed: one pane fills the tab, and the other is back once it no longer does.
    await window.show([4], "4,5");
    await window.show([4, 5]);
    await window.show([4], "4,5");
    expect(released).toEqual([]);
    await window.show([1, 2, 3]);

    expect(started).toEqual([1, 2, 3, 4, 5]);
  });

  it("keeps the last chat a pane showed, whatever its tab holds beside it", async () => {
    const window = windowOn([1, 2, 3, 4]);
    await window.settled([1, 2, 3, 4]);
    await window.show([1, 2, 3, 5], "1,2,3,4");
    await window.show([1, 2, 3, 4]);

    expect(started).toEqual([1, 2, 3, 4, 5]);
    expect(released).toEqual([]);
  });

  it("holds no more than the last tab and the last pane to leave, over many of both", async () => {
    const window = windowOn([1, 2, 3]);
    await window.settled([1, 2, 3]);
    await window.show([4, 5, 6]);
    for (const other of [7, 8, 9]) await window.show([4, 5, other], "4,5,6");

    // On screen: 4, 5 and 9. Kept: the tab of 1, 2 and 3, and 8. Not 6 or 7.
    await waitFor(() => expect(released).toEqual([6, 7]));
  });

  it("keeps a tab of one pane and a tab of three in turn, and lets go of the one before", async () => {
    const window = windowOn([9]);
    await window.settled([9]);
    await window.show([1, 2, 3]);
    await window.show([8]);
    await window.show([1, 2, 3]);

    // The tab of three on screen has room beside it for the tab just left alone.
    await waitFor(() => expect(released).toEqual([9]));
    expect(started).toEqual([9, 1, 2, 3, 8]);
  });
});
