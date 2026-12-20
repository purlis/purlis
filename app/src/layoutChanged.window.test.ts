// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { emit, listen } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { APPEARANCE } from "./appearance";
import { setSectionOpen, useClosedSections } from "./explorerSections";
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
import { aboutThisMachine, GLOBAL, sayAboutThisMachine } from "./windowprefs";

/**
 * **Two windows never put back each other's preferences** (#9988). A window writes only the
 * keys it changed, and tells every window which keys those were and what they hold now; each
 * other window takes them into its own copy and the stores that read them, writing nothing.
 */

const PATH = "/home/op/.config/purlis/layout.json";

/** Every patch the window asked the core to write, parsed. */
let written: Record<string, unknown>[] = [];
/** Every "layout changed" this window told. */
let told: LayoutChanged[] = [];
/** Every person's layer the window asked the engine for (`theme_person`), as sent. */
let asked: (string | null)[] = [];
let stop: (() => void) | undefined;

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
  sayAboutThisMachine("layout", undefined);
  mockIPC(
    (cmd, args) => {
      if (cmd === "write_layout") written.push(JSON.parse((args as { text: string }).text));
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

  it("carries the arrangement while the Inbox says anything about the layout", async () => {
    // Such as a write that failed: the word is taken back only by a write that carried what it
    // was about, so a text size alone never clears it.
    vi.useFakeTimers();
    sayAboutThisMachine("layout", { severity: "warn", detail: "a word", remedy: "a way out" });
    setTextSize("window", 18);
    await vi.runAllTimersAsync();
    expect(written).toHaveLength(1);
    expect(written[0].regions).toBeDefined();
    expect(aboutThisMachine().map((one) => one.subject)).not.toContain("layout");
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

  it("is not taken in again by the window that told it", async () => {
    stop = listenForLayoutChanges();
    await emit(LAYOUT_CHANGED, {
      from: "main",
      patch: { version: 2, rail: null },
    } satisfies LayoutChanged);
    await new Promise((settled) => setTimeout(settled, 0));
    expect(RAIL_MODE.value()).toBe("auto");
  });
});
