// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { FitAddon } from "@xterm/addon-fit";
import App from "./App";
import { aTabForEachChat } from "./laidOut.testkit";
import { letGoOfKeptTerminals } from "./keptTerminals";
import { boxOf, layOut, layOutAsABrowserDoes } from "./paneTerminals.testkit";

/**
 * **The window while a side column's edge or the Panel's is dragged** (#11106), with the real
 * terminal and the real `react-resizable-panels`. Such an edge changes the room of every pane, and
 * of the chat strip, at each pixel. What is counted is work, never time: how often the project's
 * view and its pane are drawn, how often the terminal is fitted, and the sizes its program is told.
 */

/** How often each was drawn. */
const draws = { view: 0, pane: 0 };

// The strip is drawn by the project's view itself and is no memo, so it is drawn whenever that is.
vi.mock("./ChatStrip", async (real) => {
  const strip = await real<typeof import("./ChatStrip")>();
  const Drawn = strip.ChatStrip;
  return {
    ...strip,
    ChatStrip: (props: React.ComponentProps<typeof Drawn>) => {
      draws.view += 1;
      return <Drawn {...props} />;
    },
  };
});
// And the terminal by its pane, with its head.
vi.mock("./SessionPane", async (real) => {
  const pane = await real<typeof import("./SessionPane")>();
  const Drawn = pane.SessionPane;
  return {
    ...pane,
    SessionPane: (props: React.ComponentProps<typeof Drawn>) => {
      draws.pane += 1;
      return <Drawn {...props} />;
    },
  };
});
vi.mock("./renderer", async (real) => ({
  ...(await real<typeof import("./renderer")>()),
  draw: () => new Promise(() => {}),
}));
vi.stubGlobal("matchMedia", (query: string) => ({
  matches: false,
  media: query,
  addEventListener: () => {},
  removeEventListener: () => {},
  addListener: () => {},
  removeListener: () => {},
}));

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;
const CHAT = {
  session: 4,
  name: "claude 4",
  cwd: `${ALPHA}/repo`,
  harness: "claude",
  in_front: true,
  resumed: null,
  fresh: null,
  profile: "claude",
  persona: null,
  unreported: null,
  guessed: null,
  pinned: false,
  label: null,
  from: null,
  sandbox: "floor",
  sandbox_why: null,
  browser_sites: null,
};

/** Every size the chat's program was told: its columns and its rows. */
const told: [columns: number, rows: number][] = [];

beforeEach(() => {
  told.length = 0;
  layOutAsABrowserDoes();
  for (const [name, side] of [
    ["offsetWidth", "width"],
    ["offsetHeight", "height"],
    ["offsetLeft", "left"],
    ["offsetTop", "top"],
  ] as const)
    vi.spyOn(HTMLElement.prototype, name, "get").mockImplementation(function (this: HTMLElement) {
      // The panel library's own parts; the strip's `+` takes no room of it here.
      return this.matches("[data-group], [data-panel], [data-separator]") ? boxOf(this)[side] : 0;
    });
  vi.spyOn(Element.prototype, "clientWidth", "get").mockImplementation(function (this: Element) {
    return boxOf(this).width;
  });
  mockIPC(
    (cmd, args) => {
      if (cmd === "resize_session") {
        const { columns, cols, rows } = args as Record<string, number>;
        told.push([columns ?? cols, rows]);
        return null;
      }
      // Its screen is never sent: only its size is looked at here.
      if (cmd === "watch_session") return new Promise(() => {});
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "opened_chats") return [CHAT];
      if (cmd === "reopened_layout") return aTabForEachChat([CHAT], () => "alpha");
      if (cmd === "plane_sidebar")
        return {
          root: PLANE,
          personas: [],
          persona: null,
          unfiled: [],
          workspaces: [{ name: "alpha", path: ALPHA, vision: "", todos: [], chats: [CHAT] }],
        };
      if (cmd === "asks_waiting") return { plane: PLANE, asks: [] };
      if (
        [
          "chat_states",
          "chats_that_would_not_start",
          "running_sessions",
          "owed_restarts",
          "mcp_failures",
          "smart_closing",
        ].includes(cmd)
      )
        return [];
      return null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  cleanup();
  clearMocks();
  letGoOfKeptTerminals();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const edge = (name: string) => screen.getByRole("separator", { name });
const frame = () => document.querySelector(".pane-frame") as HTMLElement;
const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));

/** The window, `width` by 1,000 pixels, with its one chat's terminal fitted and at rest. */
async function shown(width: number) {
  render(
    <div data-box={`0,0,${width},1000`}>
      <App />
    </div>,
  );
  await waitFor(() => expect(document.querySelector(".pane-frame .xterm")).not.toBeNull());
  await waitFor(() => within(frame()).getByRole("button", { name: /^More for / }));
  layOut();
  await act(() => new Promise((resolve) => setTimeout(resolve, 200)));
  layOut();
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
}

/** Takes hold of `name`'s edge, and gives what moves the hand to so many pixels from there. */
function held(name: string, along: "x" | "y") {
  const on = edge(name);
  const from = boxOf(on);
  const at = (by: number) => ({
    pointerId: 1,
    pointerType: "mouse",
    button: 0,
    buttons: 1,
    clientX: from.left + (along === "x" ? by : 5),
    clientY: from.top + (along === "y" ? by : 5),
  });
  fireEvent.pointerDown(on, at(0));
  return (by: number) => {
    fireEvent.pointerMove(on, at(by));
    layOut();
    wait(16);
  };
}

/** What moving the hand from `from` to `to`, a pixel a frame, costs before it has rested. */
function costOf(moveTo: (by: number) => void, from: number, to: number) {
  told.length = 0;
  draws.view = draws.pane = 0;
  vi.mocked(FitAddon.prototype.fit).mockClear();
  const by = Math.sign(to - from);
  for (let step = from + by; step !== to + by; step += by) moveTo(step);
  return { ...draws, fits: vi.mocked(FitAddon.prototype.fit).mock.calls.length };
}

describe("the window while an edge around its panes is dragged (#11106)", () => {
  it.each([
    ["Resize the left sidebar", "x", 40],
    ["Resize the right sidebar", "x", -40],
    ["Resize the Panel", "y", -40],
  ] as const)(
    "draws nothing for forty pixels of %s, and tells the program one size",
    async (name, along, steps) => {
      await shown(2400);
      const was = boxOf(frame());

      expect(costOf(held(name, along), 0, steps)).toEqual({ view: 0, pane: 0, fits: 0 });
      // The pane did follow the hand: it is what the edge took from it.
      const now = boxOf(frame());
      expect({ width: was.width - now.width, height: was.height - now.height }).toEqual({
        width: expect.closeTo(along === "x" ? 40 : 0, 0),
        height: expect.closeTo(along === "y" ? 40 : 0, 0),
      });
      expect(told).toEqual([]);

      wait(100);
      expect(told).toEqual([[Math.floor(now.width / 10), Math.floor(now.height / 10)]]);
    },
  );

  it("refuses Split right at the very pixel its halves get too narrow, and draws for that alone", async () => {
    await shown(1200);
    const split = () => within(frame()).getByRole("button", { name: "Split right" });
    const refused = () => split().matches('[aria-disabled="true"], :disabled');
    // To ten pixels above the least a pane that splits has, 600, with no part of its head to go.
    const moveTo = held("Resize the left sidebar", "x");
    const near = Math.round(boxOf(frame()).width) - 610;
    moveTo(near);
    expect(boxOf(frame()).width).toBeCloseTo(610, 0);
    expect(refused()).toBe(false);

    const cost = costOf(moveTo, near, near + 20);
    expect(refused()).toBe(true);
    expect(cost).toEqual({ view: 1, pane: 1, fits: 0 });
  });
});
