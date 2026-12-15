// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, renderHook, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { BuildShown, BuildSlotsShown } from "./bindings";
import { readAgain } from "./reads";
import {
  BUILDS_ASKED_EVERY,
  BUILDS_ASKED_WHILE_OPEN,
  BuildsItem,
  buildsCounted,
  lastedSaid,
  ordinal,
  standingSaid,
  useBuildSlots,
  whoseSaid,
} from "./BuildSlots";

// What the host answered is beside the point here: which reads are asked again, and when.
vi.mock("./reads", async (actual) => ({
  ...(await actual<typeof import("./reads")>()),
  readAgain: vi.fn(),
  useRead: vi.fn(() => undefined),
}));

// A window that goes dark and comes back by hand: what is asked while it is dark is owed, once.
const drawing = vi.hoisted(() => ({ dark: false, owed: new Set<() => void>() }));
vi.mock("./whenDrawing", () => ({
  whenDrawing: (run: () => void) => {
    if (!drawing.dark) {
      run();
      return () => undefined;
    }
    drawing.owed.add(run);
    return () => drawing.owed.delete(run);
  },
}));

afterEach(cleanup);

/** The window is drawn again: what it owed runs. */
function drawnAgain() {
  drawing.dark = false;
  const owed = [...drawing.owed];
  drawing.owed.clear();
  for (const run of owed) run();
}

/** The projects whose build slots were asked again, in order. */
function askedAgain(): unknown[] {
  return vi.mocked(readAgain).mock.calls.map(([read]) => read.queryKey);
}

const held: BuildShown = {
  id: 3,
  chat: 4,
  name: "steward",
  workspace: "smart-ide",
  label: "cargo test",
  standing: "held",
  place: null,
  for_secs: 95,
};

const waiting: BuildShown = {
  id: 8,
  chat: null,
  name: null,
  workspace: null,
  label: "a build",
  standing: "waiting",
  place: 2,
  for_secs: 3700,
};

describe("the Builds item (#9561)", () => {
  it("counts the slots held, and those waiting only where any wait", () => {
    expect(buildsCounted({ slots: 3, builds: [held, waiting] })).toBe("1 of 3 · 1 waiting");
    expect(buildsCounted({ slots: 3, builds: [held] })).toBe("1 of 3");
    expect(buildsCounted({ slots: 3, builds: [] })).toBeUndefined();
    expect(buildsCounted(null)).toBeUndefined();
  });

  it("says where each build stands and for how long", () => {
    expect(standingSaid(held)).toBe("Building for 1m");
    expect(standingSaid(waiting)).toBe("2nd in line, waiting for 1h 1m");
    expect(standingSaid({ ...held, standing: "narrow", for_secs: 30 })).toBe(
      "Building 2 cores wide after its wait, for 30s",
    );
    expect(lastedSaid(7200)).toBe("2h");
    expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 103].map(ordinal)).toEqual([
      "1st",
      "2nd",
      "3rd",
      "4th",
      "11th",
      "12th",
      "13th",
      "21st",
      "22nd",
      "103rd",
    ]);
  });

  it("names a chat of another project by nothing of its own", () => {
    expect(whoseSaid(held)).toBe("steward");
    expect(whoseSaid({ ...held, name: null })).toBe("Chat 4");
    expect(whoseSaid(waiting)).toBe("A chat in another project");
  });

  it("is drawn only while a build holds or waits for a slot", () => {
    const empty: BuildSlotsShown = { slots: 3, builds: [] };
    const { rerender } = render(<BuildsItem slots={empty} plane="/p/demo" />);
    expect(screen.queryByTestId("status-builds")).toBeNull();
    rerender(<BuildsItem slots={{ slots: 3, builds: [held, waiting] }} plane="/p/demo" />);
    // Its name holds the word it shows.
    expect(screen.getByTestId("status-builds")).toHaveAccessibleName("Builds: 1 of 3 · 1 waiting");
  });

  it("lists a build of another held project by its label and time alone, and opens nothing for it", async () => {
    // The host named the other project to this window, which holds it: its line still says
    // nothing of it, as `build_slots` answers it for this project alone.
    const opened = vi.fn();
    render(
      <BuildsItem
        slots={{ slots: 3, builds: [held, waiting] }}
        plane="/p/demo"
        onOpenChat={opened}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: /^Builds:/ }));
    const list = await screen.findByRole("grid", {
      name: "Builds holding or waiting for a slot",
    });
    const [own, other] = within(list).getAllByRole("row");
    expect(own).toHaveTextContent("steward");
    expect(own).toHaveTextContent("smart-ide · demo · Building for 1m");
    expect(other).toHaveTextContent("A chat in another project");
    expect(other).toHaveTextContent("2nd in line, waiting for 1h 1m");
    expect(other).not.toHaveTextContent("demo");
    await userEvent.click(other);
    expect(opened).not.toHaveBeenCalled();
    await userEvent.click(own);
    expect(opened).toHaveBeenCalledWith(4);
  });
});

describe("the Builds item's asks (#9561)", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    vi.mocked(readAgain).mockClear();
    drawing.dark = false;
    drawing.owed.clear();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("asks its own project's slots again on a beat, owes one ask while dark, and stops when gone", () => {
    const { unmount } = renderHook(() => useBuildSlots("/p/demo"));
    expect(askedAgain()).toEqual([]);
    vi.advanceTimersByTime(BUILDS_ASKED_EVERY);
    expect(askedAgain()).toEqual([["buildSlots", "/p/demo"]]);
    // Dark: the beats owe one ask between them.
    drawing.dark = true;
    vi.advanceTimersByTime(3 * BUILDS_ASKED_EVERY);
    expect(askedAgain()).toHaveLength(1);
    drawnAgain();
    expect(askedAgain()).toEqual([
      ["buildSlots", "/p/demo"],
      ["buildSlots", "/p/demo"],
    ]);
    unmount();
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(3 * BUILDS_ASKED_EVERY);
    expect(askedAgain()).toHaveLength(2);
  });

  it("asks at once as its list opens, and on its shorter beat only while the window is drawn", () => {
    render(<BuildsItem slots={{ slots: 3, builds: [held, waiting] }} plane="/p/demo" />);
    expect(askedAgain()).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: /^Builds:/ }));
    expect(askedAgain()).toEqual([["buildSlots", "/p/demo"]]);
    vi.advanceTimersByTime(BUILDS_ASKED_WHILE_OPEN);
    expect(askedAgain()).toHaveLength(2);
    drawing.dark = true;
    vi.advanceTimersByTime(4 * BUILDS_ASKED_WHILE_OPEN);
    expect(askedAgain()).toHaveLength(2);
    drawnAgain();
    expect(askedAgain()).toHaveLength(3);
  });
});
