// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Group, Panel } from "react-resizable-panels";
import { FitAddon } from "@xterm/addon-fit";
import { SessionPane } from "./SessionPane";
import { EvenedSeparator } from "./LayoutPanes";
import { letGoOfKeptTerminals } from "./keptTerminals";
import { boxOf, layOut, layOutAsABrowserDoes } from "./paneTerminals.testkit";

/**
 * **A terminal while an edge beside it is dragged** (#11106), with the real pane, the real xterm
 * and the real `react-resizable-panels`. What is counted is work, never time: how often a terminal
 * is fitted, and which sizes its program is told.
 */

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

/** Every size a program was told: its chat, its columns and its rows. */
const told: [session: number, columns: number, rows: number][] = [];

beforeEach(() => {
  told.length = 0;
  vi.useFakeTimers();
  layOutAsABrowserDoes();
  for (const [name, side] of [
    ["offsetWidth", "width"],
    ["offsetHeight", "height"],
  ] as const)
    vi.spyOn(HTMLElement.prototype, name, "get").mockImplementation(function (this: HTMLElement) {
      return boxOf(this)[side];
    });
  mockIPC((cmd, args) => {
    if (cmd !== "resize_session") return new Promise(() => {});
    const { session, columns, cols, rows } = args as Record<string, number>;
    told.push([session, columns ?? cols, rows]);
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  letGoOfKeptTerminals();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const chat = (session: number) => (
  <SessionPane plane="/planes/one" session={session} focused={false} onFocus={() => {}} />
);

/** Two chats side by side in 1,000 by 600 pixels, 50 columns of 10 pixels each. */
function Split({ second = true }: { second?: boolean }) {
  return (
    <div data-box="0,0,1000,600">
      <Group orientation="horizontal">
        <Panel id="pane-a" defaultSize="50%" minSize="10%">
          {chat(1)}
        </Panel>
        <EvenedSeparator sides={["pane-a", "pane-b"]} onEven={() => {}} />
        <Panel id="pane-b" defaultSize="50%" minSize="10%">
          {second && chat(2)}
        </Panel>
      </Group>
    </div>
  );
}

const edge = () => screen.getByRole("separator", { name: "Resize the split" });
const mouse = { pointerId: 1, pointerType: "mouse", button: 0, clientY: 300 };

/** Takes hold of the edge, which is drawn at 500. */
const take = () => fireEvent.pointerDown(edge(), { ...mouse, buttons: 1, clientX: 500 });

/** One frame of a drag: the pointer at `x`, what that lays out, and the time a frame takes. */
function moveTo(x: number) {
  fireEvent.pointerMove(edge(), { ...mouse, buttons: 1, clientX: x });
  layOut();
  act(() => vi.advanceTimersByTime(16));
}

const letGo = (x: number) => {
  fireEvent.pointerUp(edge(), { ...mouse, buttons: 0, clientX: x });
  layOut();
};

const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));

/** The split drawn, each terminal fitted as it first comes up, and what that cost forgotten. */
function shown() {
  const drawn = render(<Split />);
  layOut();
  wait(1000);
  told.length = 0;
  vi.mocked(FitAddon.prototype.fit).mockClear();
  return drawn;
}

const fits = () => vi.mocked(FitAddon.prototype.fit).mock.calls.length;

describe("a terminal while an edge beside it is dragged (#11106)", () => {
  it("is laid out once for one drag, and its program told one size, however many steps", () => {
    shown();
    take();
    // Thirty steps of ten pixels: each is a column more for one chat and one less for the other.
    for (let step = 1; step <= 30; step++) moveTo(500 + step * 10);
    letGo(800);
    wait(1000);
    // The frames did follow the hand: the last size is the one it was let go at.
    expect(told.filter(([session]) => session === 1).at(-1)).toEqual([1, 80, 60]);
    expect(told.filter(([session]) => session === 2).at(-1)).toEqual([2, 20, 60]);
    expect({ sizesTold: told.length, fits: fits() }).toEqual({ sizesTold: 2, fits: 2 });
  });
});
