// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { emit, listen } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { APPEARANCE, setDensity, setMinimumContrast } from "./appearance";
import { EXPLORER_SECTIONS, setSectionOpen, useClosedSections } from "./explorerSections";
import { DEFAULT_NOTIFICATIONS, NOTIFICATIONS } from "./notificationPrefs";
import { RAIL_MODE } from "./railMode";
import { onScreenReaderMode } from "./screenReader";
import {
  forgetThisLaunch,
  LAYOUT_CHANGED,
  listenForLayoutChanges,
  settleLayout,
  type LayoutChanged,
} from "./regions";
import { onTextSizes, setTextSize, textSizes } from "./textSize";
import {
  aboutThisMachine,
  GLOBAL,
  sayAboutThisMachine,
  usingTheDefaultLayout,
} from "./windowprefs";

/**
 * **Two windows never put back each other's preferences** (#9988). A window writes only the
 * keys it changed, and the core tells every window which keys those were and what they hold now;
 * each window takes them into its own copy and the stores that read them, writing nothing.
 */

const PATH = "/home/op/.config/purlis/layout.json";

/** Every patch the window asked the core to write, parsed. */
let written: Record<string, unknown>[] = [];
/** Every "layout changed" this window told. */
let told: LayoutChanged[] = [];
/** Every person's layer the window asked the engine for (`theme_person`), as sent. */
let asked: (string | null)[] = [];
let stop: (() => void) | undefined;
/** What the core answers the next writes with, in order; a write past them lands at once. */
let answers: Promise<unknown>[] = [];

/**
 * Holds the next write until it is let go, landed or refused. A refusal may come before the
 * window sends the write that takes it, so the answer is marked handled when it is made: the
 * write that takes it still gets the rejection, and a refusal waiting in the queue is not
 * reported as unhandled.
 */
function held(): { land: () => void; refuse: (why: string) => void } {
  let land = () => {};
  let refuse: (why: string) => void = () => {};
  const answer = new Promise((resolve, reject) => {
    land = () => resolve(null);
    refuse = (why) => reject(new Error(why));
  });
  answer.catch(() => {});
  answers.push(answer);
  return { land: () => land(), refuse: (why) => refuse(why) };
}

/** What the core tells every window once `from`'s write of `patch` landed. */
const tell = (from: string, patch: Omit<LayoutChanged["patch"], "version">) =>
  emit(LAYOUT_CHANGED, { from, patch: { version: 2, ...patch } } satisfies LayoutChanged);

const settled = () => new Promise((done) => setTimeout(done, 20));
const inTheInbox = () => aboutThisMachine().map((one) => one.subject);

beforeEach(() => {
  (globalThis as Record<string, unknown>)[GLOBAL] = {
    layout: {
      path: PATH,
      found: true,
      document: { version: 2, regions: [], rail: "auto", text: { window: 14, terminal: 13 } },
      trouble: null,
    },
    theme: { path: "", found: false, document: null, trouble: null },
  };
  forgetThisLaunch();
  written = [];
  told = [];
  asked = [];
  answers = [];
  sayAboutThisMachine("layout", undefined);
  mockIPC(
    (cmd, args) => {
      if (cmd === "write_layout") {
        written.push(JSON.parse((args as { text: string }).text));
        return answers.shift() ?? null;
      }
      if (cmd === "theme_person") asked.push((args as { appearance: string | null }).appearance);
      return null;
    },
    { shouldMockEvents: true },
  );
});
afterEach(() => {
  stop?.();
  stop = undefined;
  clearMocks();
  vi.useRealTimers();
});

describe("a preference changed in this window", () => {
  it("is written as the one key it changed, and the window tells no window itself", async () => {
    const unlisten = await listen<LayoutChanged>(LAYOUT_CHANGED, ({ payload }) => {
      told.push(payload);
    });
    stop = unlisten;
    RAIL_MODE.set("shown");
    await waitFor(() => expect(written).toHaveLength(1));
    // The rail back at its default is taken out of the file: null, and nothing else sent.
    expect(written[0]).toEqual({ version: 2, rail: null });
    // The core's command tells every window, under the file's lock, in the order the file took
    // the writes; a window telling them too would be heard twice, and out of that order.
    await new Promise((settled) => setTimeout(settled, 50));
    expect(told).toEqual([]);
  });

  it("is written with the arrangement while the Inbox says the file is not in force", async () => {
    (globalThis as Record<string, unknown>)[GLOBAL] = {
      layout: {
        path: PATH,
        found: true,
        document: { version: 9, regions: [] },
        trouble: "is version 9, and this purlis reads versions 1 and 2",
      },
      theme: { path: "", found: false, document: null, trouble: null },
    };
    forgetThisLaunch();
    await settleLayout();
    expect(aboutThisMachine().map((one) => one.subject)).toContain("layout");

    RAIL_MODE.set("auto");

    await waitFor(() => expect(written).toHaveLength(1));
    // The notice said the next change replaces the file: so it carries the arrangement drawn.
    expect(Object.keys(written[0]).sort()).toEqual(["rail", "regions", "version"]);
    await waitFor(() =>
      expect(aboutThisMachine().map((one) => one.subject)).not.toContain("layout"),
    );
  });

  it("whose write failed is sent again with the next write, and only then is the word taken back", async () => {
    held().refuse("the disk is full");
    RAIL_MODE.set("shown");
    await waitFor(() => expect(inTheInbox()).toContain("layout"));

    // It fails again beside another change: both are still owed, and the word stands.
    held().refuse("the disk is full");
    NOTIFICATIONS.set({ ...DEFAULT_NOTIFICATIONS, finishedAfter: 12 });
    await waitFor(() => expect(written).toHaveLength(2));
    await settled();
    expect(written[1]).toMatchObject({ rail: null, notifications: { finishedAfter: 12 } });
    expect(inTheInbox()).toContain("layout");

    setTextSize("window", 18);
    await waitFor(() => expect(written).toHaveLength(3));
    // What failed and what changed, and nothing this window did not change.
    expect(Object.keys(written[2]).sort()).toEqual(["notifications", "rail", "text", "version"]);
    await waitFor(() => expect(inTheInbox()).not.toContain("layout"));

    // Landed, so it is owed no more.
    setTextSize("window", 19);
    await waitFor(() => expect(written).toHaveLength(4));
    expect(Object.keys(written[3]).sort()).toEqual(["text", "version"]);
  });

  it("whose write failed goes with a write that was already waiting behind it", async () => {
    const first = held();
    RAIL_MODE.set("shown");
    NOTIFICATIONS.set({ ...DEFAULT_NOTIFICATIONS, finishedAfter: 12 });
    first.refuse("the disk is full");
    await waitFor(() => expect(written).toHaveLength(2));
    expect(written[1]).toMatchObject({ rail: null, notifications: { finishedAfter: 12 } });
    await settled();
    expect(inTheInbox()).not.toContain("layout");
  });

  it("whose write failed is let go of once another window changed it", async () => {
    stop = listenForLayoutChanges();
    held().refuse("the disk is full");
    RAIL_MODE.set("shown");
    await waitFor(() => expect(inTheInbox()).toContain("layout"));

    await tell("split-1", { rail: "auto" });
    await waitFor(() => expect(RAIL_MODE.value()).toBe("auto"));
    // The file has a later choice, and this window draws it: nothing is left to keep.
    expect(inTheInbox()).not.toContain("layout");

    setTextSize("window", 18);
    await waitFor(() => expect(written).toHaveLength(2));
    expect(Object.keys(written[1]).sort()).toEqual(["text", "version"]);
  });

  it("asks a mounted view for Explorer's sections once for a fold with no project open", () => {
    const read = vi.spyOn(EXPLORER_SECTIONS, "value");
    const readsOf = (fold: () => void) => {
      const before = read.mock.calls.length;
      fold();
      return read.mock.calls.length - before;
    };
    const unmounted = readsOf(() => setSectionOpen("files", false));
    renderHook(() => useClosedSections());
    let mounted = 0;
    act(() => {
      mounted = readsOf(() => setSectionOpen("files", true));
    });
    read.mockRestore();
    expect(mounted - unmounted).toBe(1);
  });

  it("whose write failed is still owed when an earlier write of it is told late", async () => {
    stop = listenForLayoutChanges();
    RAIL_MODE.set("shown");
    await waitFor(() => expect(written).toHaveLength(1));
    held().refuse("the disk is full");
    RAIL_MODE.set("auto");
    await waitFor(() => expect(inTheInbox()).toContain("layout"));

    await tell("main", { rail: null });
    await settled();
    expect(RAIL_MODE.value()).toBe("auto");
    expect(inTheInbox()).toContain("layout");

    setTextSize("window", 18);
    await waitFor(() => expect(written).toHaveLength(3));
    expect(written[2].rail).toBe("auto");
  });

  it("whose write failed twice is let go of when another window changed it in between", async () => {
    stop = listenForLayoutChanges();
    held().refuse("the disk is full");
    RAIL_MODE.set("shown");
    await waitFor(() => expect(inTheInbox()).toContain("layout"));

    // The next change sends it again; another window's choice lands while that write waits.
    const retry = held();
    NOTIFICATIONS.set({ ...DEFAULT_NOTIFICATIONS, finishedAfter: 12 });
    await waitFor(() => expect(written).toHaveLength(2));
    expect(written[1]).toMatchObject({ rail: null });
    await tell("split-1", { rail: "auto" });
    retry.refuse("the disk is full");

    // The later choice wins: this window draws it, and does not write its own over it.
    await waitFor(() => expect(RAIL_MODE.value()).toBe("auto"));
    NOTIFICATIONS.set({ ...DEFAULT_NOTIFICATIONS, finishedAfter: 13 });
    await waitFor(() => expect(written).toHaveLength(3));
    expect(Object.keys(written[2]).sort()).toEqual(["notifications", "version"]);
  });

  it("refused every time is let go of after three tries, and the rest is kept", async () => {
    for (let one = 0; one < 3; one++) held().refuse("rail: not a mode");
    RAIL_MODE.set("shown");
    await waitFor(() => expect(written).toHaveLength(1));
    for (const after of [12, 13]) {
      NOTIFICATIONS.set({ ...DEFAULT_NOTIFICATIONS, finishedAfter: after });
      await waitFor(() => expect(written).toHaveLength(after - 10));
      expect(written[after - 11]).toMatchObject({ rail: null });
    }
    await settled();
    const word = aboutThisMachine().find((one) => one.subject === "layout");
    expect(`${word?.detail} ${word?.remedy}`).toMatch(/project rail.*stopped trying/);

    // The change refused beside it is still owed, and goes with the next write, which lands.
    setTextSize("window", 18);
    await waitFor(() => expect(written).toHaveLength(4));
    expect(Object.keys(written[3]).sort()).toEqual(["notifications", "text", "version"]);
    expect(written[3]).toMatchObject({ notifications: { finishedAfter: 13 } });
    // What was let go of is still said: it is not in the file.
    await settled();
    expect(inTheInbox()).toContain("layout");

    // Changed again, it is tried again, and once it lands nothing is left to say.
    RAIL_MODE.set("auto");
    await waitFor(() => expect(written).toHaveLength(5));
    expect(Object.keys(written[4]).sort()).toEqual(["rail", "version"]);
    await waitFor(() => expect(inTheInbox()).not.toContain("layout"));
  });

  it("whose write failed is not sent again once the default layout is used", async () => {
    held().refuse("the disk is full");
    RAIL_MODE.set("shown");
    await waitFor(() => expect(inTheInbox()).toContain("layout"));
    usingTheDefaultLayout();

    setTextSize("window", 18);
    await waitFor(() => expect(written).toHaveLength(2));
    expect(Object.keys(written[1]).sort()).toEqual(["text", "version"]);
  });

  it("folded in a project is written with the machine's sections, in one write", async () => {
    setSectionOpen("files", false, "/home/op/project");

    await waitFor(() => expect(written).toHaveLength(1));
    await new Promise((settled) => setTimeout(settled, 50));
    expect(written).toHaveLength(1);
    expect(Object.keys(written[0]).sort()).toEqual(["explorer", "projects", "version"]);
    expect(written[0].explorer).toEqual({ closed: ["files"] });
    expect(written[0].projects).toEqual({
      "/home/op/project": { explorer: { closed: ["files"] } },
    });
  });

  it("is written as the text sizes alone when a size changed", async () => {
    vi.useFakeTimers();
    setTextSize("window", 18);
    await vi.runAllTimersAsync();
    expect(written).toEqual([{ version: 2, text: { window: 18, terminal: 13 } }]);
  });
});

describe("a layout changed in another window", () => {
  it("updates this window's copy and the stores that read it, and writes nothing", async () => {
    stop = listenForLayoutChanges();
    const sized: number[] = [];
    const unsize = onTextSizes((sizes) => sized.push(sizes.window));
    expect(RAIL_MODE.value()).toBe("auto");

    await emit(LAYOUT_CHANGED, {
      from: "split-1",
      patch: {
        version: 2,
        rail: null,
        text: { window: 20, terminal: 13 },
        notifications: { ...DEFAULT_NOTIFICATIONS, finishedAfter: 12 },
      },
    } satisfies LayoutChanged);

    await waitFor(() => expect(RAIL_MODE.value()).toBe("shown"));
    expect(textSizes().window).toBe(20);
    expect(sized).toEqual([20]);
    expect(NOTIFICATIONS.value().finishedAfter).toBe(12);
    unsize();
    // Nothing this window holds was changed by it, so nothing is written back.
    await new Promise((settled) => setTimeout(settled, 400));
    expect(written).toEqual([]);
  });

  it("reaches what listens for a preference, such as every chat's terminal", async () => {
    stop = listenForLayoutChanges();
    const heard: boolean[] = [];
    const unheard = onScreenReaderMode((on) => heard.push(on));

    await emit(LAYOUT_CHANGED, {
      from: "split-1",
      patch: { version: 2, screenReader: true },
    } satisfies LayoutChanged);

    await waitFor(() => expect(heard).toEqual([true]));
    unheard();
    await new Promise((settled) => setTimeout(settled, 0));
    expect(written).toEqual([]);
  });

  it("draws the person's appearance it carries", async () => {
    stop = listenForLayoutChanges();

    await emit(LAYOUT_CHANGED, {
      from: "split-1",
      patch: { version: 2, appearance: { density: "compact" } },
    } satisfies LayoutChanged);

    await waitFor(() => expect(asked).toEqual([JSON.stringify({ density: "compact" })]));
    expect(APPEARANCE.value()).toEqual({ density: "compact" });
    expect(written).toEqual([]);
  });

  it("redraws Explorer's sections it carries", async () => {
    stop = listenForLayoutChanges();
    const { result } = renderHook(() => useClosedSections());
    expect(result.current.size).toBe(0);

    await act(() =>
      emit(LAYOUT_CHANGED, {
        from: "split-1",
        patch: { version: 2, explorer: { closed: ["files"] } },
      } satisfies LayoutChanged),
    );

    await waitFor(() => expect([...result.current]).toEqual(["files"]));
    expect(written).toEqual([]);
  });
});

/** The file takes two windows' writes of one key in some order, and tells them in it: this
 *  window ends on the last one, as every other does (#10063). */
describe("a preference two windows change at once", () => {
  it("ends as this window's when the file took it last", async () => {
    stop = listenForLayoutChanges();
    const mine = held();
    RAIL_MODE.set("shown");
    await waitFor(() => expect(written).toHaveLength(1));

    await tell("split-1", { rail: "auto" });
    await tell("main", { rail: null });
    mine.land();

    await settled();
    expect(RAIL_MODE.value()).toBe("shown");
  });

  it("ends as the other window's when the file took that last", async () => {
    stop = listenForLayoutChanges();
    const mine = held();
    RAIL_MODE.set("shown");
    await waitFor(() => expect(written).toHaveLength(1));

    await tell("main", { rail: null });
    await tell("split-1", { rail: "auto" });
    mine.land();

    await waitFor(() => expect(RAIL_MODE.value()).toBe("auto"));
    await settled();
    expect(written).toHaveLength(1);
  });

  it("ends as this window's when its own change is told after its write answered", async () => {
    stop = listenForLayoutChanges();
    const mine = held();
    RAIL_MODE.set("shown");
    await waitFor(() => expect(written).toHaveLength(1));

    await tell("split-1", { rail: "auto" });
    mine.land();
    await settled();
    await tell("main", { rail: null });

    await waitFor(() => expect(RAIL_MODE.value()).toBe("shown"));
  });

  it("keeps the appearance the file took last, whichever part each changed", async () => {
    stop = listenForLayoutChanges();
    const mine = held();
    setDensity("compact");
    await waitFor(() => expect(written).toHaveLength(1));

    await tell("split-1", { appearance: { contrast: "more" } });
    await tell("main", { appearance: { density: "compact" } });
    mine.land();
    await settled();
    expect(APPEARANCE.value()).toEqual({ density: "compact" });

    const again = held();
    setMinimumContrast("more");
    await waitFor(() => expect(written).toHaveLength(2));
    await tell("main", { appearance: { density: "compact", contrast: "more" } });
    await tell("split-1", { appearance: { density: "comfortable" } });
    again.land();
    await waitFor(() => expect(APPEARANCE.value()).toEqual({ density: "comfortable" }));
  });

  it("is never drawn back to an earlier change of this window's own", async () => {
    stop = listenForLayoutChanges();
    const drawn: string[] = [];
    const undraw = RAIL_MODE.on((mode) => drawn.push(mode));
    const first = held();
    const second = held();
    RAIL_MODE.set("shown");
    RAIL_MODE.set("auto");
    await waitFor(() => expect(written).toHaveLength(1));
    await tell("main", { rail: null });
    first.land();
    await waitFor(() => expect(written).toHaveLength(2));
    await tell("main", { rail: "auto" });
    second.land();
    await settled();
    undraw();
    expect(drawn).toEqual(["shown", "auto"]);
  });

  it("keeps a text size still settling here over one another window wrote meanwhile", async () => {
    stop = listenForLayoutChanges();
    setTextSize("window", 18);
    await tell("split-1", { text: { window: 20, terminal: 13 } });
    await waitFor(() => expect(written).toHaveLength(1));
    expect(written[0]).toEqual({ version: 2, text: { window: 18, terminal: 13 } });
    await tell("main", { text: { window: 18, terminal: 13 } });
    await settled();
    expect(textSizes().window).toBe(18);
  });
});
